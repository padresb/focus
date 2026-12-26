use super::*;
use std::fs;
use violet::{Canvas,faceplate::{look,themes::THEMES}};

struct Temp(PathBuf);
impl Temp {
    fn new()->Self {
        use std::sync::atomic::{AtomicUsize,Ordering};
        static NEXT:AtomicUsize=AtomicUsize::new(0);
        let n=NEXT.fetch_add(1,Ordering::Relaxed);
        let dir=std::env::temp_dir().join(format!("focus-test-{}-{n}",std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn app(&self,ms:u64)->App {App::new(&self.0.join("timer"),2,at(ms))}
}
impl Drop for Temp {
    fn drop(&mut self) {let _=fs::remove_dir_all(&self.0);}
}

fn at(ms:u64)->Clock {
    let day=violet::time::days_from_civil(2026,12,15) as u64;
    Clock {wall:day*86_400_000+20*60*MINUTE+ms,uptime:3_600_000+ms}
}

fn tap(a:&mut App,x:i32,y:i32,ms:u64) {
    for kind in [TOUCH_DOWN,TOUCH_UP] {a.touch(kind,x*2,y*2,at(ms));}
}

#[test]
fn real_touch_targets_persist_and_resume_to_a_single_completion() {
    let tmp=Temp::new();
    let mut a=tmp.app(0);
    tap(&mut a,150,110,0);
    tap(&mut a,235,506,0);
    assert_eq!(a.timer.duration(),50*MINUTE);
    assert_eq!(a.wait(at(250),true),Duration::from_millis(750));
    tap(&mut a,226,110,300);
    assert_eq!(a.timer.preset,1);
    tap(&mut a,230,502,1180);
    let mut a=tmp.app(5000);
    assert_eq!(a.timer.mode,Mode::Paused);
    assert_eq!(a.timer.left(at(9999)),50*MINUTE-1180);
    tap(&mut a,235,506,10_000);
    let finish=50*MINUTE-1180+10_000;
    let mut a=tmp.app(finish+23);
    assert!(a.completion);
    assert_eq!(a.timer.total(),1);
    tap(&mut a,220,505,finish+600);
    assert!(a.timer.rest);
    let done=tmp.app(finish+11*MINUTE);
    assert_eq!(done.timer.total(),1);
    assert_eq!(done.timer.mode,Mode::Done);
    assert!(!tmp.app(finish+12*MINUTE).completion);
}

#[test]
fn custom_controls_have_cancel_and_no_break_options() {
    let dir=Temp::new();
    let mut a=dir.app(0);
    tap(&mut a,292,109,0);
    tap(&mut a,280,274,0);
    tap(&mut a,54,660,0);
    assert!(a.draft.is_none());
    assert_eq!(a.timer.plan().work,25);
    tap(&mut a,292,109,0);
    tap(&mut a,280,274,0);
    tap(&mut a,56,490,0);
    tap(&mut a,240,655,0);
    let mut a=dir.app(1);
    assert_eq!(a.timer.plan(),Plan{work:35,rest:0});
    tap(&mut a,200,506,3);
    a.touch(TOUCH_DOWN,400,1000,at(35*MINUTE));
    a.touch(TOUCH_UP,400,1000,at(35*MINUTE+3));
    assert_eq!(a.timer.mode,Mode::Done,"an expiring press must not start another timer");
    assert!(!a.timer.break_next());
    tap(&mut a,60,500,35*MINUTE+15);
    assert_eq!(a.timer.mode,Mode::Ready);
    assert_eq!(a.timer.total(),1);
}

#[test]
fn interrupted_save_retries_and_unreadable_original_stays_untouched() {
    let dir=Temp::new();
    let mut a=dir.app(0);
    a.activate(Action::Primary,at(0));
    let temp=a.file.with_extension("tmp");
    fs::create_dir(&temp).unwrap();
    assert!(a.tick(at(25*MINUTE)));
    assert!(a.unsaved);
    assert_eq!(Timer::load(&a.file).unwrap().mode,Mode::Running);
    fs::remove_dir(temp).unwrap();
    tap(&mut a,180,717,26*MINUTE);
    assert!(!a.unsaved);
    assert_eq!(dir.app(30*MINUTE).timer.total(),1);
    fs::write(&a.file,b"damaged").unwrap();
    let mut a=dir.app(0);
    assert!(a.locked);
    a.activate(Action::Primary,at(0));
    assert_eq!(fs::read(a.file).unwrap(),b"damaged");
}

#[test]
fn reset_uptime_rebases_once_without_a_backward_jump() {
    let dir=Temp::new();
    let mut a=dir.app(0);
    let before=Clock {wall:at(0).wall,uptime:18_000};
    a.activate(Action::Primary,before);
    let after=Clock {wall:at(20*MINUTE).wall,uptime:100};
    let a=App::new(&a.file,2,after);
    let later=Clock {wall:after.wall+20_000,uptime:20_100};
    assert_eq!(a.timer.left(later),5*MINUTE-20_000);
    assert_eq!(App::new(&a.file,2,later).timer.left(later),5*MINUTE-20_000);
}
fn save_render(c: &Canvas, name: &str) {
    let Some(dir) = std::env::var_os("FOCUS_RENDER") else { return };
    let mut bytes = vec![0u8; 54];
    bytes[..2].copy_from_slice(b"BM");
    for (offset, n) in [(2,54+720*1600*3u32),(10,54),(14,40),(18,720),(22,1600)] {
        bytes[offset..offset+4].copy_from_slice(&n.to_le_bytes());
    }
    bytes[26] = 1;
    bytes[28] = 24;
    for row in c.px.chunks_exact(720).rev() {
        for p in row { bytes.extend_from_slice(&p.to_le_bytes()[..3]); }
    }
    fs::write(Path::new(&dir).join(format!("{name}.bmp")),bytes).unwrap();
}

#[test]
fn faceplate_renderings_cover_both_appearances_and_custom_sheet() {
    let dir=Temp::new();
    let mut a=dir.app(0);
    let f=fp::Typography::load();
    let mut c=Canvas::new(720,1600);
    let ivory=look::elfenbein();
    let theme=&THEMES[ivory.theme.unwrap()];
    let (g,b,_)=look::colours(theme,false,false,ivory.ground,ivory.boxes);
    let night=look::night();
    let (dg,db,_)=look::colours(theme,true,false,night.ground,night.boxes);
    let mut render=|a:&App,name:&str,dark:bool,t:u64| {
        let (g,b)=if dark{(&dg,&db)}else{(&g,&b)};
        view::draw(a,&mut c,&f,g,b,at(t));
        assert!(c.px.contains(&b.strong));
        save_render(&c,name);
    };
    render(&a,"ready",false,0);
    const DAY:u64=86_400_000;
    for day in [0,2,3,4,5,5,6,6] {
        a.timer.reset();
        a.timer.start(at(day*DAY),2);
        a.timer.tick(at(day*DAY+25*MINUTE));
    }
    let t=6*DAY+30*MINUTE;
    a.timer.reset();
    a.timer.start(at(t),2);
    render(&a,"focus",false,t+7*MINUTE+18_000);
    render(&a,"night",true,t+7*MINUTE+18_000);
    a.timer.tick(at(t+25*MINUTE));
    render(&a,"complete",false,t+25*MINUTE);
    a.timer.start(at(t+25*MINUTE),2);
    render(&a,"break",true,t+26*MINUTE+32_000);
    a.timer.reset();
    a.draft=Some(Plan{work:37,rest:8});
    render(&a,"custom",false,t);
}

#[test]
fn guide_keeps_focus_running_without_touching_the_timer() {
    let dir = Temp::new();
    let mut app = dir.app(0);
    tap(&mut app,235,506,0);
    let mut guide = help::Guide::default();
    for kind in [TOUCH_DOWN,TOUCH_UP] {
        let event = Event {kind, x:668, y:100, t_us:0, code:0, value:0};
        assert!(guide.handle(&event,true));
    }
    assert!(guide.open());
    assert!(app.tick(at(25*MINUTE)));
    assert_eq!(app.timer.total(),1);
    assert_eq!(app.timer.mode,Mode::Done);
    assert!(!app.tick(at(25*MINUTE+500)));
}
