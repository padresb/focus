mod help;
mod timer;
mod view;

use std::{io,path::{Path,PathBuf},sync::mpsc::RecvTimeoutError,time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
use timer::{Clock,Mode,Plan,Timer,MINUTE};
use violet::{device::*,faceplate as fp};

pub const SUBTITLE: &str = "Time your work and breaks";
pub const GUIDE: &[(&str, &str)] = &[
    ("Start a session",
     "Pick one task. Choose 25 / 5 for 25 minutes of focus followed by a five-minute break. Tap Start focus to begin."),
    ("Choose a length",
     "Try 50 / 10 for longer work or 15 min for a short session without a break. Custom lets you choose both lengths."),
    ("Take a break",
     "When focus ends, tap Start break or Skip break. Start your next focus session when you are ready."),
    ("Pause or reset",
     "Pause saves the remaining time. Resume continues the countdown. Reset cancels the session and unlocks the presets."),
    ("Build a streak",
     "Finish a focus session each day. The dots show the last seven days, with a ring around today. Breaks do not count."),
    ("Away from the timer",
     "Time keeps passing while you read this guide or switch apps. There is no background alarm."),
];

const PATH:&str="/data/focus/timer";

fn clock()->Clock {
    let wall=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
    // Monotonic timestamps are comparable across app processes on VioletOS.
    let mut t=libc::timespec {tv_sec:0,tv_nsec:0};
    // SAFETY: t is writable and its lifetime covers the call.
    let uptime=if unsafe {libc::clock_gettime(libc::CLOCK_MONOTONIC,&mut t)}==0 {
        t.tv_sec as u64*1000+t.tv_nsec as u64/1_000_000
    } else {wall};
    Clock {wall,uptime}
}

fn city()->usize {
    violet::sys("get time.city").trim().parse().ok().filter(|&n|n<violet::CITIES.len()).unwrap_or(0)
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Action {
    Preset(usize),Custom,Change(bool,i8),Apply,Cancel,Primary,Reset,Retry,
}

struct App {
    file:PathBuf,
    timer:Timer,
    city:usize,
    down:Option<Action>,
    draft:Option<Plan>,
    unsaved:bool,
    locked:bool,
    completion:bool,
}

impl App {
    fn new(path:&Path,city:usize,now:Clock)->Self {
        let saved=Timer::load(path);
        let mut app=Self {
            file:path.to_owned(),city,locked:saved.is_err(),timer:saved.unwrap_or_else(|_|Timer::new()),
            down:None,draft:None,unsaved:false,completion:false,
        };
        if !app.tick(now) && app.timer.recover(now) {app.save();}
        app
    }

    fn save(&mut self) {
        self.unsaved=!self.locked && self.timer.save(&self.file).is_err();
    }

    fn tick(&mut self,now:Clock)->bool {
        if !self.timer.tick(now) {return false;}
        self.down=None;
        self.completion=true;
        self.save();
        true
    }

    fn activate(&mut self,key:Action,now:Clock) {
        use Action::*;
        if self.tick(now) {return;}
        match key {
            Primary=>{
                if self.timer.mode==Mode::Running {
                    self.timer.pause(now);
                    violet::haptic("tick");
                } else {
                    self.timer.start(now,self.city);
                    violet::haptic("press");
                }
            }
            Reset=>{self.timer.reset();violet::haptic("tick");}
            Preset(i)=>{
                if !self.timer.set(i,self.timer.custom) {return;}
                violet::haptic("tick");
            }
            Custom=>{
                if !self.timer.active() {self.draft=Some(self.timer.custom);}
                return;
            }
            Change(work,delta)=>{
                if let Some(plan)=&mut self.draft {plan.adjust(work,delta);violet::haptic("tick");}
                return;
            }
            Cancel=>{self.draft=None;return;}
            Apply=>{
                let Some(plan)=self.draft.take() else {return};
                if !self.timer.set(3,plan) {return;}
                violet::haptic("press");
            }
            Retry=>{}
        }
        self.save();
    }

    fn touch(&mut self,kind:u16,x:i32,y:i32,now:Clock) {
        if self.tick(now) {return;}
        let target=view::hit(self,x,y);
        if kind==TOUCH_DOWN {self.down=target;}
        if kind==TOUCH_MOVE && self.down!=target {self.down=None;}
        if kind==TOUCH_UP {
            if let Some(key)=self.down.take().filter(|&k|Some(k)==target) {self.activate(key,now);}
        }
    }

    fn wait(&self,now:Clock,focused:bool)->Duration {
        let ms=if self.timer.mode==Mode::Running {
            let left=self.timer.left(now).max(1);
            if focused {(left-1)%1000+1} else {left}
        } else if focused {MINUTE-now.wall%MINUTE} else {3_600_000};
        Duration::from_millis(ms)
    }
}

fn main()->io::Result<()> {
    let mut screen=Screen::open()?;
    let events=events()?;
    let mut canvas=screen.canvas();
    let f=fp::Typography::load();
    let mut app=App::new(Path::new(PATH),city(),clock());
    let mut focused=true;
    let mut redraw=true;
    let mut guide = help::Guide::default();
    loop {
        let frame=Instant::now();
        let now=clock();
        redraw|=app.tick(now);
        redraw|=guide.tick();
        if focused && redraw {
            if std::mem::take(&mut app.completion) {violet::haptic("success");}
            if !guide.open() { view::draw(&app,&mut canvas,&f,fp::g(),fp::b(),now); }
            guide.draw(&mut canvas,&f);
            screen.show_all(&canvas);
            redraw=false;
        }
        match events.recv_timeout(guide.wait(app.wait(now,focused)).saturating_sub(frame.elapsed())) {
            Ok(e) if e.kind==LIFECYCLE && e.value==QUIT=>break,
            Ok(e) if e.kind==LIFECYCLE && e.value==FOCUS_LOST=>{
                focused=false;
                guide.cancel_touch();
                app.down=None;
                if app.unsaved {app.save();}
            }
            Ok(e) if e.focus_gained()=>{
                focused=true;
                fp::refresh();
                app.city=city();
                redraw=true;
            }
            Ok(e) if focused && guide.handle(&e,app.draft.is_none() && app.down.is_none())=>redraw=true,
            Ok(e) if focused && matches!(e.kind,TOUCH_DOWN|TOUCH_MOVE|TOUCH_UP)=>{
                app.touch(e.kind,e.x,e.y,clock());
                redraw=true;
            }
            Err(RecvTimeoutError::Timeout)=>redraw=true,
            Err(RecvTimeoutError::Disconnected)=>break,
            _=>{}
        }
    }
    if app.unsaved {app.save();}
    Ok(())
}

#[cfg(test)]
mod tests;
