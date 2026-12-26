//! Count elapsed milliseconds against the monotonic clock. Only calendar
//! labels and the fallback after a reset of the uptime clock use wall time.
use std::{collections::BTreeMap, fs, io::{self,Read,Write}, path::Path};
use violet::time;

pub const MINUTE:u64=60_000;

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct Clock {
    pub wall:u64,
    pub uptime:u64,
}

impl Clock {
    fn elapsed(self, now:Clock)->u64 {
        now.uptime.checked_sub(self.uptime).unwrap_or_else(|| now.wall.saturating_sub(self.wall))
    }

    pub fn day(self,city:usize)->i64 {
        let utc=(self.wall/1000) as i64;
        let offset=time::offset(time::zone(city),utc).map_or(0,|o|o.seconds);
        (utc+offset).div_euclid(86_400)
    }
}

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub struct Plan {
    pub work:u8,
    pub rest:u8,
}

impl Plan {
    pub fn valid(self)->bool {(1..=99).contains(&self.work) && self.rest<=60}
    pub fn adjust(&mut self,work:bool,change:i8) {
        if work {self.work=(self.work as i16+change as i16).clamp(1,99) as u8;}
        else {self.rest=(self.rest as i16+change as i16).clamp(0,60) as u8;}
    }
}

pub const PRESETS:[Plan;3]=[Plan {work:25,rest:5},Plan {work:50,rest:10},Plan {work:15,rest:0}];

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Mode {Ready,Running,Paused,Done}

#[derive(Debug,PartialEq,Eq)]
pub struct Timer {
    pub custom:Plan,
    pub preset:usize,
    pub mode:Mode,
    pub rest:bool,
    anchor:Clock,
    remaining:u64,
    city:usize,
    days:BTreeMap<i64,u32>,
}

impl Timer {
    pub fn new()->Self {
        Self {custom:Plan {work:30,rest:5},preset:0,mode:Mode::Ready,rest:false,
            anchor:Clock::default(),remaining:25*MINUTE,city:0,days:BTreeMap::new()}
    }

    pub fn plan(&self)->Plan {PRESETS.get(self.preset).copied().unwrap_or(self.custom)}
    pub fn active(&self)->bool {matches!(self.mode,Mode::Running|Mode::Paused)}
    pub fn duration(&self)->u64 {
        let plan=self.plan();
        let minutes=if self.rest {plan.rest} else {plan.work};
        u64::from(minutes)*MINUTE
    }
    pub fn left(&self,now:Clock)->u64 {
        if self.mode==Mode::Running {self.remaining.saturating_sub(self.anchor.elapsed(now))}
        else {self.remaining}
    }
    pub fn count(&self,day:i64)->u32 {self.days.get(&day).copied().unwrap_or(0)}
    pub fn total(&self)->u64 {self.days.values().map(|&n|n as u64).sum()}
    pub fn streak(&self,day:i64)->u32 {
        let mut last=if self.count(day)>0 {day}else{day-1};
        let mut count=0;
        while self.count(last)>0 {count+=1;last-=1;}
        count
    }

    pub fn set(&mut self,preset:usize,custom:Plan)->bool {
        if self.active() || preset>PRESETS.len() || !custom.valid() {return false;}
        self.preset=preset;
        self.custom=custom;
        self.reset();
        true
    }

    pub fn reset(&mut self) {
        self.rest=false;
        self.mode=Mode::Ready;
        self.remaining=self.duration();
        self.anchor=Clock::default();
    }

    pub fn break_next(&self)->bool {
        self.mode==Mode::Done && !self.rest && self.plan().rest>0
    }

    pub fn start(&mut self,now:Clock,city:usize) {
        if self.mode==Mode::Running {return;}
        if self.mode==Mode::Done {
            self.rest=self.break_next();
            self.remaining=self.duration();
        }
        self.anchor=now;
        self.city=city;
        self.mode=Mode::Running;
    }

    pub fn pause(&mut self,now:Clock) {
        if self.mode!=Mode::Running || self.tick(now) {return;}
        self.remaining=self.left(now);
        self.mode=Mode::Paused;
    }

    /// Re-anchor an unfinished session after a reset of the uptime clock.
    /// Otherwise elapsed time would jump when uptime reaches the old anchor.
    pub fn recover(&mut self,now:Clock)->bool {
        if self.mode!=Mode::Running || now.uptime>=self.anchor.uptime {return false;}
        self.remaining=self.left(now);
        self.anchor=now;
        true
    }

    /// Called before any button action and after loading the saved state.
    /// The phase transition and ledger update share one durable snapshot.
    pub fn tick(&mut self,now:Clock)->bool {
        if self.mode!=Mode::Running || self.left(now)!=0 {return false;}
        if !self.rest {
            // If this is the first launch in days, credit the scheduled finish
            // in the session's city, not the time that the app came back.
            let finish=Clock {wall:self.anchor.wall+self.remaining,uptime:0};
            let n=self.days.entry(finish.day(self.city)).or_default();
            *n=n.saturating_add(1);
        }
        self.mode=Mode::Done;
        self.remaining=0;
        true
    }

    pub fn save(&self,path:&Path)->io::Result<()> {
        let tmp=path.with_extension("tmp");
        let write=||->io::Result<()> {
            if let Some(dir)=path.parent() {fs::create_dir_all(dir)?;}
            let mut out=fs::File::create(&tmp)?;
            out.write_all(&self.bytes())?;
            out.sync_all()?;
            drop(out);
            fs::rename(&tmp,path)
        };
        let result=write();
        if result.is_err() {let _=fs::remove_file(tmp);}
        result
    }

    pub fn load(path:&Path)->io::Result<Self> {
        let input=match fs::File::open(path) {
            Err(e) if e.kind()==io::ErrorKind::NotFound=>return Ok(Self::new()),
            other=>other?,
        };
        let mut bytes=Vec::new();
        input.take(1_000_000).read_to_end(&mut bytes)?;
        Self::parse(&bytes).ok_or_else(||io::Error::other("invalid focus history"))
    }

    fn bytes(&self)->Vec<u8> {
        let mut data=b"FCS1".to_vec();
        let mode=match self.mode {Mode::Ready=>0,Mode::Running=>1,Mode::Paused=>2,Mode::Done=>3};
        data.extend_from_slice(&[self.custom.work,self.custom.rest,self.preset as u8,mode,
            self.rest as u8,self.city as u8]);
        for t in [self.anchor.wall,self.anchor.uptime,self.remaining] {data.extend_from_slice(&t.to_le_bytes());}
        for (day,n) in &self.days {
            data.extend_from_slice(&day.to_le_bytes());
            data.extend_from_slice(&n.to_le_bytes());
        }
        data.extend_from_slice(&checksum(&data).to_le_bytes());
        data
    }

    fn parse(data:&[u8])->Option<Self> {
        if data.len()<38 || !data.starts_with(b"FCS1") || (data.len()-38)%12!=0 {return None;}
        let (body,suffix)=data.split_at(data.len()-4);
        if checksum(body).to_le_bytes()!=suffix {return None;}
        let custom=Plan {work:body[4],rest:body[5]};
        let preset=body[6] as usize;
        let mode=match body[7] {0=>Mode::Ready,1=>Mode::Running,2=>Mode::Paused,3=>Mode::Done,_=>return None};
        let rest=body[8]==1;
        let city=body[9] as usize;
        if !custom.valid() || preset>PRESETS.len() || body[8]>1 || city>=violet::CITIES.len() {return None;}
        let read=|i:usize|u64::from_le_bytes(body[i..i+8].try_into().unwrap());
        let anchor=Clock {wall:read(10),uptime:read(18)};
        let remaining=read(26);
        let mut timer=Self {custom,preset,mode,rest,anchor,remaining,city,days:BTreeMap::new()};
        if timer.duration()==0 || remaining>timer.duration() || (remaining==0)!=(mode==Mode::Done) ||
            (mode==Mode::Ready && (rest || remaining!=timer.duration())) ||
            anchor.wall.checked_add(remaining).is_none() {return None;}
        for pair in body[34..].chunks_exact(12) {
            let day=i64::from_le_bytes(pair[..8].try_into().unwrap());
            let count=u32::from_le_bytes(pair[8..].try_into().unwrap());
            if count==0 || timer.days.insert(day,count).is_some() {return None;}
        }
        Some(timer)
    }
}

fn checksum(bytes:&[u8])->u32 {
    let (mut a,mut b)=(1,0);
    for &byte in bytes {
        a=(a+u32::from(byte))%65521;
        b=(b+a)%65521;
    }
    (b<<16)|a
}

#[cfg(test)]
mod tests {
    use super::*;
    const PACIFIC:usize=2;
    const DAY:u64=86_400_000;

    fn at(t:u64)->Clock {Clock {wall:1_797_840_000_000+t,uptime:123_456+t}}
    fn roundtrip(t:&Timer)->Timer {Timer::parse(&t.bytes()).unwrap()}

    #[test]
    fn presets_and_custom_limits_cannot_change_during_a_session() {
        let mut t=Timer::new();
        for (i,p) in PRESETS.iter().enumerate() {
            assert!(t.set(i,t.custom));
            assert_eq!(t.duration(),u64::from(p.work)*MINUTE);
        }
        let mut p=t.custom;
        p.adjust(true,110);
        p.adjust(false,-100);
        assert_eq!(p,Plan{work:99,rest:0});
        t.set(3,p);
        t.start(at(0),PACIFIC);
        assert!(!t.set(1,p));
        t.pause(at(30));
        assert!(!t.set(1,p));
        t.reset();
        assert_eq!(t.left(at(45)),99*MINUTE);
        assert_eq!(t.total(),0);
    }

    #[test]
    fn pause_relaunch_resume_and_break_never_duplicate_a_session() {
        let mut t=Timer::new();
        t.start(at(0),PACIFIC);
        t.pause(at(537));
        let mut t=roundtrip(&t);
        assert_eq!(t.left(at(DAY)),25*MINUTE-537);
        t.start(at(DAY),PACIFIC);
        let end=DAY+25*MINUTE-537;
        assert!(!t.tick(at(end-1)));
        assert!(t.tick(at(end)));
        assert!(!t.tick(at(end)));
        let mut t=roundtrip(&t);
        assert!(!t.tick(at(end+1)));
        assert!(t.break_next());
        t.start(at(end+100),PACIFIC);
        assert_eq!(t.duration(),5*MINUTE);
        assert!(t.tick(at(end+5*MINUTE+100)));
        t.start(at(end+6*MINUTE),PACIFIC);
        assert!(!t.rest);
        assert_eq!(t.total(),1);
    }

    #[test]
    fn asleep_at_midnight_credits_the_day_of_completion() {
        let day=time::days_from_civil(2026,12,26);
        let midnight=day as u64*DAY+8*60*MINUTE;
        for (lead,expected) in [(25*MINUTE+1,day-1),(25*MINUTE,day),(8*MINUTE,day)] {
            let mut t=Timer::new();
            t.start(Clock{wall:midnight-lead,uptime:110},PACIFIC);
            let mut t=roundtrip(&t);
            assert!(t.tick(Clock{wall:midnight+DAY,uptime:DAY+lead+110}));
            assert_eq!(t.count(expected),1);
            assert_eq!(t.total(),1);
        }
    }

    #[test]
    fn repeated_days_skips_and_calendar_rollback_preserve_the_ledger() {
        let mut t=Timer::new();
        let first=at(0).day(PACIFIC);
        for day in [0,1,1,2,4,3] {
            t.reset();
            t.start(at(day*DAY),PACIFIC);
            assert!(t.tick(at(day*DAY+25*MINUTE)));
        }
        assert_eq!(t.count(first+1),2);
        assert_eq!(t.streak(first+4),5);
        assert_eq!(t.streak(first+5),5);
        assert_eq!(t.streak(first+6),0);
        assert_eq!(t.streak(first+2),3);
        assert_eq!(roundtrip(&t).total(),6);
    }

    #[test]
    fn clock_edits_do_not_change_elapsed_time_and_reboot_falls_back_to_wall() {
        let mut t=Timer::new();
        t.start(at(0),PACIFIC);
        let mut changed=at(5*MINUTE);
        changed.wall+=DAY;
        assert_eq!(t.left(changed),20*MINUTE);
        changed.wall-=2*DAY;
        assert_eq!(t.left(changed),20*MINUTE);
        let reboot=Clock {uptime:100,wall:at(25*MINUTE).wall};
        assert!(t.tick(reboot));
        assert_eq!(t.total(),1);
    }

    #[test]
    fn daylight_saving_weekend_has_local_calendar_days() {
        let spring=time::days_from_civil(2026,3,8);
        let midnight=spring as u64*DAY+8*60*MINUTE;
        assert_eq!(Clock{wall:midnight,uptime:0}.day(PACIFIC),spring);
        assert_eq!(Clock{wall:midnight+23*60*MINUTE-1,uptime:0}.day(PACIFIC),spring);
        assert_eq!(Clock{wall:midnight+23*60*MINUTE,uptime:0}.day(PACIFIC),spring+1);
    }

    #[test]
    fn corrupt_snapshots_fail_without_inventing_a_session() {
        let mut bytes=Timer::new().bytes();
        assert!(Timer::parse(&bytes[..34]).is_none());
        bytes[7]=3;
        assert!(Timer::parse(&bytes).is_none());
    }
}
