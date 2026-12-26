use crate::{App,Action,Clock,Mode,Plan};
use std::f32::consts::{FRAC_PI_2,TAU};
use violet::{Canvas,Color,mix,faceplate::{self as fp,Roles,Typography,studio::rect}};
use Action::*;

struct Button {
    key:Action,
    area:[f32;4],
    label:&'static str,
    strong:bool,
    enabled:bool,
}

fn buttons(a:&App)->Vec<Button> {
    let mut out=Vec::new();
    let mut add=|key,area,label,strong,enabled|out.push(Button {key,area,label,strong,enabled});
    if let Some(plan)=a.draft {
        for work in [true,false] {
            let n=if work {plan.work}else{plan.rest};
            let (min,max)=if work {(1,99)}else{(0,60)};
            let y=if work {252.}else{473.};
            for (i,(d,label)) in [(-5,"−5"),(-1,"−1"),(1,"+1"),(5,"+5")].into_iter().enumerate() {
                add(Change(work,d),[22.+80.*i as f32,y,76.,48.],label,false,if d<0 {n>min}else{n<max});
            }
        }
        add(Cancel,[12.,627.,115.,62.],"Cancel",false,true);
        add(Apply,[131.,627.,217.,62.],"Use custom",true,true);
    } else {
        let t=&a.timer;
        for (i,label) in ["25 / 5","50 / 10","15 min","Custom"].into_iter().enumerate() {
            let key=if i==3 {Custom}else{Preset(i)};
            add(key,[12.+85.*i as f32,85.,81.,48.],label,t.preset==i,!t.active());
        }
        let primary=match t.mode {
            Mode::Running=>"Pause",
            Mode::Paused=>"Resume",
            Mode::Done if t.break_next()=>"Start break",
            _=>"Start focus",
        };
        let secondary=if t.break_next() || (t.rest && t.active()) {"Skip break"}else{"Reset"};
        add(Reset,[12.,476.,117.,63.],secondary,false,t.mode!=Mode::Ready);
        add(Primary,[133.,476.,215.,63.],primary,true,true);
    }
    if a.unsaved {add(Retry,[12.,696.,336.,45.],"Not saved · Tap to retry",false,true);}
    out
}

pub fn hit(a:&App,px:i32,py:i32)->Option<Action> {
    let (u,v)=(px as f32/2.,py as f32/2.);
    for key in buttons(a) {
        let [x,y,w,h]=key.area;
        if key.enabled && (x..x+w).contains(&u) && (y..y+h).contains(&v) {return Some(key.key);}
    }
    None
}

fn style(size:f32)->fp::Style {fp::Style{size,line:20.,weight:500,..fp::t().body}}

fn mid(c:&mut Canvas,f:&Typography,text:&str,x:f32,y:f32,size:f32,color:Color) {
    f.label_mid(c,style(size),text,x-120.,x+120.,y-10.,color);
}

fn numbers(c:&mut Canvas,s:&str,x:f32,y:f32,h:f32,ink:Color) {
    let w=fp::numerals_width(s,h);
    fp::numerals(c,s,x-w/2.,y-h/2.,h,ink);
}

fn face(a:&App,c:&mut Canvas,f:&Typography,b:&Roles,now:Clock) {
    let t=&a.timer;
    let ms=t.left(now);
    let seconds=ms.div_ceil(1000);
    let fraction=ms as f32/t.duration() as f32;
    let (cx,cy)=(180.,304.);
    c.circle(cx*2.,cy*2.,308.,b.key);
    // A 60-dot ring, with every fifth mark enlarged.
    for i in 0..60 {
        let angle=i as f32*TAU/60.-FRAC_PI_2;
        let (s,k)=angle.sin_cos();
        let lit=(60.*fraction-i as f32).clamp(0.,1.);
        let color=mix(b.key,b.ink_1,0.15+0.85*lit);
        let size=if i%5==0 {8.5}else{5.6};
        c.circle(2.*cx+k*275.,2.*cy+s*275.,size,color);
    }
    let phase=match (t.mode,t.rest) {
        (Mode::Done,true)=>"Break complete",
        (Mode::Done,false)=>"Focus complete",
        (Mode::Paused,true)=>"Break paused",
        (Mode::Paused,false)=>"Focus paused",
        (_,true)=>"Break",
        (_,false)=>"Focus",
    };
    mid(c,f,phase,cx,cy-73.,17.,b.ink_1);
    numbers(c,&format!("{:02}:{:02}",seconds/60,seconds%60),cx,cy,60.,b.ink_1);
    let plan=t.plan();
    let caption=if t.rest || (t.mode==Mode::Done && !t.break_next()) {
        format!("{} min focus next",plan.work)
    } else if plan.rest==0 {"No break".into()}
    else {format!("{} min break next",plan.rest)};
    mid(c,f,&caption,cx,cy+73.,14.,b.ink_2);
}

fn stats(a:&App,c:&mut Canvas,f:&Typography,b:&Roles,day:i64) {
    let t=&a.timer;
    c.round_rect(rect(12.,557.,336.,135.),43.,b.key);
    let data=[("Today",t.count(day) as u64),("Day streak",t.streak(day) as u64),("Total",t.total())];
    for (i,(name,n)) in data.into_iter().enumerate() {
        let x=68.+112.*i as f32;
        mid(c,f,&n.to_string(),x,586.,if n<10000 {23.}else{16.},b.ink_1);
        mid(c,f,name,x,611.,13.,b.ink_2);
    }
    let weekdays=["Mon","Tue","Wed","Thu","Fri","Sat","Sun"];
    for i in 0..7 {
        let x=45.+45.*i as f32;
        let d=day-6+i;
        let name=weekdays[(d+3).rem_euclid(7) as usize];
        if d==day {c.circle(x*2.,1287.,16.,b.ink_1);c.circle(x*2.,1287.,13.,b.key);}
        c.circle(x*2.,1287.,8.,if t.count(d)>0 {b.ink_1}else{b.ink_4});
        mid(c,f,name,x,668.,12.,if d==day {b.ink_1}else{b.ink_2});
    }
}

fn custom(c:&mut Canvas,f:&Typography,g:&Roles,b:&Roles,p:Plan) {
    for (name,n,y) in [("Focus",p.work,101.),("Break",p.rest,322.)] {
        c.round_rect(rect(12.,y,336.,209.),44.,b.key_well);
        mid(c,f,name,180.,y+30.,17.,b.ink_1);
        if n==0 {
            mid(c,f,"No break",180.,y+96.,27.,b.ink_1);
        } else {
            numbers(c,&format!("{n:02}"),157.,y+94.,54.,b.ink_1);
            mid(c,f,"min",231.,y+106.,19.,b.ink_2);
        }
    }
    mid(c,f,"Set the break to zero to skip it.",180.,572.,14.,g.ink_2);
}

pub fn draw(a:&App,c:&mut Canvas,f:&Typography,g:&Roles,b:&Roles,now:Clock) {
    c.fill(c.bounds(),g.chassis);
    if let Some(p)=a.draft {
        mid(c,f,"Custom timer",180.,56.,18.,g.ink_1);
        custom(c,f,g,b,p);
    } else {
        crate::help::header_ink(c,f,"Focus Timer",crate::SUBTITLE,g.ink_1,g.ink_2);
        face(a,c,f,b,now);
        stats(a,c,f,b,now.day(a.city));
        if !a.locked && !a.unsaved && a.timer.mode==Mode::Ready && a.timer.total()==0 {
            mid(c,f,"Pick a length, then tap Start focus.",180.,719.,14.,g.ink_2);
        }
    }
    for btn in buttons(a) {
        let [x,y,w,h]=btn.area;
        let pressed=a.down==Some(btn.key);
        let fill=match (btn.strong,pressed) {
            (true,true)=>b.strong_pressed,(true,false)=>b.strong,
            (false,true)=>b.key_pressed,(false,false)=>b.key,
        };
        let ink=if btn.key==Retry {b.fault} else if btn.strong {b.on_strong}
            else if btn.enabled {b.ink_1}else{b.ink_3};
        c.round_rect(rect(x,y,w,h),if h>54.{39.}else{31.},fill);
        mid(c,f,btn.label,x+w/2.,y+h/2.,if h>54. {16.}else{14.},ink);
    }
    if a.locked {mid(c,f,"Can’t read history. Original file kept.",180.,719.,13.,g.fault);}
    fp::home_indicator(c);
}
