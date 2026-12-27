//! Проверка видео без консоли: orbit-play --probe клип.h265 папка [ширина высота]
use crate::ctrl::Codec;
use crate::video::*;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

pub fn run(a: &[String]) -> windows::core::Result<()> {
    let hevc = !a[0].ends_with("264");
    let num = |i: usize, d: u32| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (w, h) = (num(2, 2560), num(3, 1440));
    let (head, frames) = cut(&std::fs::read(&a[0]).unwrap(), hevc);
    println!("заголовок {} байт, кадров {}", head.len(), frames.len());
    let g = Gpu::new()?;
    println!("{} nvidia={}", g.name, g.nvidia);
    let mut d = Decoder::new(&g, if hevc { Codec::Hevc } else { Codec::H264 }, 1920, 1080, 60)?;
    let mut s = Scaler::new(&g)?;
    let out = g.texture(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET, false)?;
    let full = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
    let mut clocks: Vec<Clock> = Mode::ALL.iter().map(|_| Clock::new(&g)).collect::<Result<_, _>>()?;
    let mut took = [vec![], vec![], vec![]];
    let (mut lag, mut times) = (vec![], vec![]);
    let shot = frames.len() * 3 / 4;
    let only = a.get(4).cloned().unwrap_or_default();
    for (i, f) in frames.iter().enumerate() {
        let mut v = if i == 0 { head.clone() } else { vec![] };
        v.extend_from_slice(f);
        let t = Instant::now();
        let p = d.decode(&v, i as i64 * 166_667)?;
        times.push(t.elapsed().as_secs_f32() * 1000.0);
        lag.push(i as i64 + 1 - d.got as i64);
        let Some(p) = p else { continue };
        for (n, m) in Mode::ALL.iter().enumerate() {
            if !only.is_empty() && only != format!("{m:?}") { continue }
            let on = clocks[n].begin(&g);
            s.show(&g, &p, *m, 0.3, &out, full)?;
            if on { clocks[n].end(&g) }
            wait(&g, &mut took[n])?;
            if i == shot { let (w, h, px) = g.pixels(&out)?; std::fs::write(format!("{}/{:?}_{w}x{h}.bgra", a[1], m), px).unwrap() }
        }
        unsafe { g.ctx.Flush() }
        std::thread::sleep(Duration::from_millis(4));
    }
    times.sort_by(|a, b| a.total_cmp(b));
    println!("картинка отстаёт на кадров: в начале {:?}, в конце {}; распаковка: середина {:.2} мс, худшие 1% {:.2} мс", &lag[..lag.len().min(6)], lag.last().unwrap(), times[times.len() / 2], times[times.len() * 99 / 100]);
    for (n, m) in Mode::ALL.iter().enumerate() { if took[n].is_empty() { continue } took[n].sort_by(|a: &f32, b| a.total_cmp(b)); println!("{}: до готовности {:.2} мс, худшие 1% {:.2} мс", m.name(), took[n][took[n].len() / 2], took[n][took[n].len() * 99 / 100]) }
    println!("расширение NVIDIA принято: {}", s.rtx);
    Ok(())
}

/// Дождаться, пока видеокарта действительно закончит.
fn wait(g: &Gpu, t: &mut Vec<f32>) -> windows::core::Result<()> { unsafe {
    let mut q = None;
    g.dev.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut q))?;
    let q = q.unwrap();
    let s = Instant::now();
    g.ctx.End(&q);
    g.ctx.Flush();
    let mut done = 0i32;
    while done == 0 { g.ctx.GetData(&q, Some(&mut done as *mut _ as _), 4, 0)?; std::hint::spin_loop() }
    t.push(s.elapsed().as_secs_f32() * 1000.0);
    Ok(())
} }

/// Окно с поддельной консолью: --mock видео звук папка потери‰
pub fn fake(a: &[String]) {
    use crate::app::{run, send, In, Order};
    let (head, frames) = cut(&std::fs::read(&a[0]).unwrap(), true);
    // кадры туда-сюда нельзя: ссылки только вперёд; повтор начинается с целого кадра
    let sound = crate::sound::ogg(&std::fs::read(&a[1]).unwrap());
    let loss = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(0);
    let feed = crate::mock::Feed { head, frames, sound, width: 1920, height: 1080, fps: 60.0, loss, swap: loss > 0, pin: false, repeat: true };
    let (ports, seen) = crate::mock::start(feed);
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = a[2].clone();
    std::thread::spawn(move || {
        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
        let shot = |n: &str| { let _ = tx.send(Order::Shot(format!("{dir}/{n}"))); };
        nap(11000); let _ = tx.send(Order::Numbers); shot("play"); nap(300);
        for m in [Mode::Plain, Mode::Fsr] { let _ = tx.send(Order::Mode(m)); nap(2500); let _ = tx.send(Order::Numbers); nap(200) }
        send(In::Key(0x73, true)); nap(700); shot("compare");
        send(In::Key(0x1b, true)); nap(700); shot("menu"); nap(300);
        send(In::Key(0x1b, true)); nap(300);
        send(In::Key(0x0d, true)); nap(150); send(In::Key(0x0d, false)); nap(300);
        let _ = tx.send(Order::Quit);
        nap(100);
        let s = seen.lock().unwrap();
        println!("консоль видела: кнопки {:02x?}, состояний {}, плохих пакетов {}, просьб о починке {}, о полном кадре {}, прощание {}", s.events, s.states, s.bad, s.corrupt, s.idr, s.bye);
    });
    if let Err(e) = run(Some(("127.0.0.1".parse().unwrap(), ports, crate::mock::paired(), false)), Some(rx), Default::default()) { println!("ошибка: {e}") }
}
/// Снимки окна без консоли: --shot папка
pub fn look(a: &[String]) {
    use crate::app::{run, send, In, Order};
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = a[0].clone();
    std::thread::spawn(move || {
        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
        let shot = |n: &str| { let _ = tx.send(Order::Shot(format!("{dir}/{n}"))); nap(400) };
        let key = |k: u16| { send(In::Key(k, true)); nap(250) };
        nap(3500); shot("home");
        key(0x0d); nap(400); shot("pair");
        for _ in 0..3 { key(0x28) } key(0x0d); for c in "1234".chars() { send(In::Char(c)) } nap(200); shot("pin");
        key(0x1b); key(0x1b); shot("home2");
        let _ = tx.send(Order::Quit);
    });
    if let Err(e) = run(None, Some(rx), Default::default()) { println!("ошибка: {e}") }
}

/// Сон, пробуждение, обрыв и прощание: --lost видео звук папка
pub fn lost(a: &[String]) {
    use crate::app::{run, Order};
    use crate::mock::{paired, MODE, WOKEN};
    use std::sync::atomic::Ordering::Relaxed;
    let (head, frames) = cut(&std::fs::read(&a[0]).unwrap(), true);
    let sound = crate::sound::ogg(&std::fs::read(&a[1]).unwrap());
    crate::mock::sleeper();
    let (ports, _) = crate::mock::start(crate::mock::Feed { head, frames, sound, width: 1920, height: 1080, fps: 60.0, loss: 0, swap: false, pin: false, repeat: true });
    let (tx, rx) = std::sync::mpsc::channel();
    let t2 = tx.clone();
    // вместо поиска в сети: спит — виден спящим, пропала связь — не виден
    std::thread::spawn(move || loop {
        let m = MODE.load(Relaxed);
        let f = crate::find::Found { ip: "127.0.0.1".parse().unwrap(), name: "Проверка".into(), id: paired().mac, ready: m == 0, ps5: true, version: String::new(), app: String::new() };
        if t2.send(Order::See(if m == 1 { vec![] } else { vec![f] })).is_err() { return }
        std::thread::sleep(Duration::from_millis(700));
    });
    let dir = a[2].clone();
    std::thread::spawn(move || {
        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
        let see = |n: &str| { println!("-- {n}"); let _ = tx.send(Order::Numbers); let _ = tx.send(Order::Shot(format!("{dir}/{n}"))); nap(300) };
        nap(1500); see("wake");
        nap(9000); see("awake"); println!("сигналов пробуждения: {}", WOKEN.load(Relaxed));
        for n in ["lost1", "lost2"] { MODE.store(1, Relaxed); nap(6500); see(n); MODE.store(0, Relaxed); nap(4500); see(&format!("{n}-back")) }
        MODE.store(1, Relaxed); nap(5500); MODE.store(3, Relaxed); nap(6000); see("asleep");
        let _ = tx.send(Order::Quit);
    });
    if let Err(e) = run(Some(("127.0.0.1".parse().unwrap(), ports, paired(), true)), Some(rx), Default::default()) { println!("ошибка: {e}") }
}

/// Качество и цена генерации: --gen клип папка номер. Каждый второй кадр убирается и сравнивается с построенным.
pub fn gen(a: &[String]) -> windows::core::Result<()> {
    let (head, frames) = cut(&std::fs::read(&a[0]).unwrap(), true);
    let g = Gpu::new()?;
    let (mut s, mut d) = (Scaler::new(&g)?, Decoder::new(&g, Codec::Hevc, 1920, 1080, 60)?);
    let t = Instant::now();
    let mut n = crate::gen::Gen::new(&g)?;
    n.wide = std::env::var_os("WIDE").is_some();
    if std::env::var_os("LSFG").is_some() { let t = Instant::now(); match crate::lsfg::Lsfg::new(&g) { Ok(l) => { println!("модель LSFG 4 готова за {} мс", t.elapsed().as_millis()); n.lsfg = Some(l) } Err(e) => { println!("{e}"); return Ok(()) } } }
    println!("подготовка шейдеров {} мс", t.elapsed().as_millis());
    let full = g.texture(1920, 1080, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET, false)?;
    let mut rt = None;
    unsafe { g.dev.CreateRenderTargetView(&full, None, Some(&mut rt))? }
    let shot: usize = a.get(2).and_then(|v| v.parse().ok()).unwrap_or(41);
    let (mut truth, mut prev, mut score, mut cost) = (vec![], vec![], vec![], [vec![], vec![]]);
    for (i, f) in frames.iter().enumerate().take(120) {
        let mut v = if i == 0 { head.clone() } else { vec![] };
        v.extend_from_slice(f);
        let Some(p) = d.decode(&v, i as i64 * 166_667)? else { continue };
        if i % 2 == 1 { s.tiny(&g, &p, &full, 1920, 1080)?; truth = g.pixels(&full)?.2; continue }
        s.tiny(&g, &p, &full, 1920, 1080)?;
        let now = g.pixels(&full)?.2;
        n.push(&g, (1920, 1080), |t| s.tiny(&g, &p, t, 1920, 1080))?;
        wait(&g, &mut cost[0])?;
        if i > 0 {
            n.make(&g, 0.5, rt.as_ref().unwrap());
            wait(&g, &mut cost[1])?;
            let made = g.pixels(&full)?.2;
            let mix: Vec<u8> = prev.iter().zip(&now).map(|(a, b): (&u8, &u8)| ((*a as u16 + *b as u16) / 2) as u8).collect();
            score.push((psnr(&made, &truth), psnr(&mix, &truth), psnr(&prev, &truth)));
            if i / 2 == shot / 2 { for (k, d) in [("made", &made), ("truth", &truth), ("mix", &mix)] { std::fs::write(format!("{}/{k}_1920x1080.bgra", a[1]), d).unwrap() } }
        }
        prev = now;
    }
    let avg = |f: fn(&(f64, f64, f64)) -> f64| score.iter().map(f).sum::<f64>() / score.len() as f64;
    println!("похожесть на настоящий кадр, дБ: построенный {:.1}, простое смешивание {:.1}, повтор прошлого {:.1}; худший построенный {:.1}", avg(|s| s.0), avg(|s| s.1), avg(|s| s.2), score.iter().map(|s| s.0).fold(99.0, f64::min));
    for (k, c) in ["поиск движения", "сборка кадра"].iter().zip(&mut cost) { c.sort_by(|a, b| a.total_cmp(b)); println!("{k}: {:.2} мс, худшие {:.2} мс", c[c.len() / 2], c[c.len() * 95 / 100]) }
    Ok(())
}

/// Генерация в живом окне: --smooth видео звук папка
pub fn smooth(a: &[String]) {
    use crate::app::{run, Order};
    let (head, frames) = cut(&std::fs::read(&a[0]).unwrap(), true);
    let sound = crate::sound::ogg(&std::fs::read(&a[1]).unwrap());
    let (ports, _) = crate::mock::start(crate::mock::Feed { head, frames, sound, width: 1920, height: 1080, fps: 60.0, loss: 0, swap: false, pin: false, repeat: true });
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = a[2].clone();
    std::thread::spawn(move || {
        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
        nap(3000);
        for m in [Mode::Fsr, Mode::Nvidia].into_iter().take(if dir == "-" { 1 } else { 2 }) { let _ = tx.send(Order::Mode(m)); for n in [0u32, 1, 2] {
            println!("-- {} генерация {n}", m.name());
            let _ = tx.send(Order::Gen(n)); nap(3200);
            let _ = tx.send(Order::Numbers); nap(100);
            if m == Mode::Fsr && dir != "-" { let _ = tx.send(Order::Shot(format!("{dir}/gen{n}"))); } nap(200);
        } }
        if dir == "-" { let _ = tx.send(Order::Gen(1)); let _ = tx.send(Order::Menu); nap(1500); let _ = tx.send(Order::Shot("shots/menu".into())); nap(300); }
        let _ = tx.send(Order::Quit);
    });
    if let Err(e) = run(Some(("127.0.0.1".parse().unwrap(), ports, crate::mock::paired(), false)), Some(rx), Default::default()) { println!("ошибка: {e}") }
}

/// Отключиться и сразу подключиться снова; консоль, которая ещё занята: --busy видео звук папка
pub fn busy(a: &[String]) {
    use crate::app::{run, Order};
    use crate::mock::MODE;
    use std::sync::atomic::Ordering::Relaxed;
    let (head, frames) = cut(&std::fs::read(&a[0]).unwrap(), true);
    let sound = crate::sound::ogg(&std::fs::read(&a[1]).unwrap());
    let (ports, seen) = crate::mock::start(crate::mock::Feed { head, frames, sound, width: 1920, height: 1080, fps: 60.0, loss: 0, swap: false, pin: false, repeat: true });
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = a[2].clone();
    std::thread::spawn(move || {
        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
        nap(2500);
        for _ in 0..4 { { let mut s = seen.lock().unwrap(); s.bye = false; s.clean = false; } let _ = tx.send(Order::Again); nap(2000); let _ = tx.send(Order::Numbers); nap(100); let s = seen.lock().unwrap(); println!("прощание принято: {}, канал закрыт чисто: {}", s.bye, s.clean); }
        MODE.store(4, Relaxed); let _ = tx.send(Order::Again); nap(5000);
        let _ = tx.send(Order::Numbers); let _ = tx.send(Order::Shot(format!("{dir}/busy"))); nap(300);
        MODE.store(0, Relaxed); nap(5000); println!("-- освободилась"); let _ = tx.send(Order::Numbers); nap(200);
        { let mut s = seen.lock().unwrap(); s.bye = false; s.clean = false; }
        let t = Instant::now(); let _ = tx.send(Order::Quit); nap(1000);
        let s = seen.lock().unwrap(); println!("после закрытия окна: прощание {}, чисто {} ({} мс)", s.bye, s.clean, t.elapsed().as_millis());
    });
    if let Err(e) = run(Some(("127.0.0.1".parse().unwrap(), ports, crate::mock::paired(), false)), Some(rx), Default::default()) { println!("ошибка: {e}") }
    std::thread::sleep(Duration::from_millis(1200));
}

fn psnr(x: &[u8], y: &[u8]) -> f64 { let e: f64 = x.chunks(4).zip(y.chunks(4)).step_by(3).map(|(p, q)| (0..3).map(|i| { let d = p[i] as f64 - q[i] as f64; d * d }).sum::<f64>()).sum::<f64>() / (x.len() as f64 / 4.0); if e < 0.01 { 68.0 } else { 10.0 * (65025.0 / e).log10() } }
/// Очистка: --clean чистый.h265 шумный.h265 папка. Насколько очищенный кадр ближе к настоящему, чем шумный.
pub fn clean(a: &[String]) -> windows::core::Result<()> {
    let load = |p: &String| cut(&std::fs::read(p).unwrap(), true);
    let ((h1, f1), (h2, f2)) = (load(&a[0]), load(&a[1]));
    let g = Gpu::new()?;
    let new = || g.texture(1920, 1080, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET, false);
    let (tx, big) = (new()?, g.texture(2560, 1440, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET, false)?);
    let at = windows::Win32::Foundation::RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
    for calm in 0..4u32 {
        let mut s = Scaler::new(&g)?;
        s.calm = calm;
        let (mut d1, mut d2) = (Decoder::new(&g, Codec::Hevc, 1920, 1080, 60)?, Decoder::new(&g, Codec::Hevc, 1920, 1080, 60)?);
        let (mut q, mut hf, mut cost) = (vec![], vec![], vec![]);
        for i in 0..40usize {
            let pack = |h: &Vec<u8>, f: &Vec<Vec<u8>>| { let mut v = if i == 0 { h.clone() } else { vec![] }; v.extend_from_slice(&f[i]); v };
            let (Some(p1), Some(p2)) = (d1.decode(&pack(&h1, &f1), i as i64 * 166_667)?, d2.decode(&pack(&h2, &f2), i as i64 * 166_667)?) else { continue };
            s.plain(&g, &p1, &tx)?;
            let truth = g.pixels(&tx)?.2;
            wait(&g, &mut vec![])?;
            if calm == 0 { s.plain(&g, &p2, &tx)? } else { s.only_clean(&g, &p2, &tx)? }
            wait(&g, &mut cost)?;
            let made = g.pixels(&tx)?.2;
            // сохранность мелких деталей: перепады соседних точек относительно настоящих
            let e = |v: &[u8]| v.chunks(4).zip(v[4..].chunks(4)).step_by(5).map(|(a, b)| (a[1] as f64 - b[1] as f64).abs()).sum::<f64>();
            if i > 9 { q.push(psnr(&made, &truth)); hf.push(e(&made) / e(&truth)) }
            if i == 30 { s.show(&g, &p2, Mode::Fsr, 0.0, &big, at)?; std::fs::write(format!("{}/clean{calm}_2560x1440.bgra", a[2]), g.pixels(&big)?.2).unwrap(); }
        }
        cost.sort_by(|a, b| a.total_cmp(b));
        println!("сила {calm}: {:.2} дБ, перепады {:.0} %, время {:.2} мс", q.iter().sum::<f64>() / q.len() as f64, 100.0 * hf.iter().sum::<f64>() / hf.len() as f64, cost[cost.len() / 2]);
    }
    Ok(())
}

/// Все виды меню: --looks папка [видео звук]. С видео — меню поверх игры.
pub fn looks(a: &[String]) {
    use crate::app::{run, Order};
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = a[0].clone();
    let live = a.len() > 2;
    let direct = live.then(|| {
        let (head, frames) = cut(&std::fs::read(&a[1]).unwrap(), true);
        let sound = crate::sound::ogg(&std::fs::read(&a[2]).unwrap());
        let (ports, _) = crate::mock::start(crate::mock::Feed { head, frames, sound, width: 1920, height: 1080, fps: 60.0, loss: 0, swap: false, pin: false, repeat: true });
        ("127.0.0.1".parse().unwrap(), ports, crate::mock::paired(), false)
    });
    std::thread::spawn(move || {
        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
        let host = |n: &str, id: &str, ready| crate::find::Found { ip: "127.0.0.1".parse().unwrap(), name: n.into(), id: id.into(), ready, ps5: true, version: String::new(), app: String::new() };
        let _ = tx.send(Order::See(vec![host("PS5 в гостиной", "aabbccddeeff", true), host("PS5 в спальне", "112233445566", false)]));
        nap(if live { 2500 } else { 400 });
        if live { let _ = tx.send(Order::Menu); nap(900); }
        for look in [0u32, 1, 2, 3, 4, 5, 10, 11] {
            let _ = tx.send(Order::Look(look));
            for page in 0..if live { 1 } else { 3 } {
                if !live { let _ = tx.send(Order::Page(page)); }
                nap(450);
                let _ = tx.send(Order::Shot(format!("{dir}/{}{look}_{page}", if live { "game" } else { "page" }))); nap(150);
            }
        }
        if !live { let _ = tx.send(Order::Look(0)); let _ = tx.send(Order::Page(3)); nap(300); let _ = tx.send(Order::Shot(format!("{dir}/edit"))); nap(150); }
        let _ = tx.send(Order::Quit);
    });
    if let Err(e) = run(direct, Some(rx), Default::default()) { println!("ошибка: {e}") }
}

/// Запуск из Orbit: --meet папка видео звук. Консоль появляется через секунду, дальше всё само.
pub fn meet(a: &[String]) {
    use crate::app::{run, send, Asked, In, Order};
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = a[0].clone();
    let (head, frames) = cut(&std::fs::read(&a[1]).unwrap(), true);
    let sound = crate::sound::ogg(&std::fs::read(&a[2]).unwrap());
    let (ports, seen) = crate::mock::start(crate::mock::Feed { head, frames, sound, width: 1920, height: 1080, fps: 60.0, loss: 0, swap: false, pin: false, repeat: true });
    let p = crate::mock::paired();
    assert!(crate::store::save_consoles(&[p.clone()]));
    let ask = Asked::read(&["--look", "3", "--hue", "c04848", "--inside", "--go"].map(String::from));
    std::thread::spawn(move || {
        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
        let shot = |n: &str| { let _ = tx.send(Order::Shot(format!("{dir}/{n}"))); nap(300) };
        let _ = tx.send(Order::Ports(ports.ctrl, ports.stream));
        nap(700); shot("meet_a");
        let _ = tx.send(Order::See(vec![crate::find::Found { ip: "127.0.0.1".parse().unwrap(), name: p.name.clone(), id: p.mac.clone(), ready: true, ps5: true, version: String::new(), app: String::new() }]));
        nap(3000); shot("meet_b");
        // меню, вверх на «Вернуться в игру», ещё вверх на «Вернуться в Orbit»
        for k in [0x1bu16, 0x26, 0x26] { send(In::Key(k, true)); nap(300) }
        shot("meet_c");
        send(In::Key(0x0d, true));
        nap(6000);
        println!("окно не закрылось само"); std::process::exit(1);
    });
    let t = Instant::now();
    if let Err(e) = run(None, Some(rx), ask) { println!("ошибка: {e}") }
    println!("закрылось само через {:.1} с", t.elapsed().as_secs_f32());
    let _ = &seen;
}

/// Сразу после отключения консоль пускает не с первого раза: --slow видео звук
pub fn slow(a: &[String]) {
    use crate::app::{run, Order};
    use crate::mock::MODE;
    use std::sync::atomic::Ordering::Relaxed;
    let (head, frames) = cut(&std::fs::read(&a[0]).unwrap(), true);
    let sound = crate::sound::ogg(&std::fs::read(&a[1]).unwrap());
    let (ports, _) = crate::mock::start(crate::mock::Feed { head, frames, sound, width: 1920, height: 1080, fps: 60.0, loss: 0, swap: false, pin: false, repeat: true });
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
        nap(2500);
        MODE.store(5, Relaxed); println!("отключаюсь и сразу подключаюсь, поток закрыт"); let _ = tx.send(Order::Again); nap(9000);
        MODE.store(6, Relaxed); println!("канал управления обрывается три раза"); let _ = tx.send(Order::Again); nap(6000); println!("сеанс просили раз: {}", crate::mock::GIVEN.load(Relaxed));
        MODE.store(4, Relaxed); println!("консоль отвечает «занято»"); let _ = tx.send(Order::Again); nap(4000);
        MODE.store(0, Relaxed); println!("консоль освободилась"); nap(8000);
        let _ = tx.send(Order::Numbers); nap(300); let _ = tx.send(Order::Quit);
    });
    if let Err(e) = run(Some(("127.0.0.1".parse().unwrap(), ports, crate::mock::paired(), false)), Some(rx), Default::default()) { println!("ошибка: {e}") }
}

/// Насколько соседние кадры различаются: --same видео
pub fn same(a: &[String]) -> windows::core::Result<()> {
    let (head, frames) = cut(&std::fs::read(&a[0]).unwrap(), true);
    let g = Gpu::new()?;
    let (mut s, mut d) = (Scaler::new(&g)?, Decoder::new(&g, Codec::Hevc, 1920, 1080, 60)?);
    let mut n = crate::gen::Same::new(&g)?;
    let (mut v, mut cost) = (vec![], vec![]);
    for (i, f) in frames.iter().enumerate() {
        let mut b = if i == 0 { head.clone() } else { vec![] };
        b.extend_from_slice(f);
        let Some(p) = d.decode(&b, i as i64 * 166_667)? else { continue };
        let t = Instant::now(); let m = n.moved(&g, &mut s, &p)?; cost.push(t.elapsed().as_secs_f32() * 1000.0);
        v.push(m);
    }
    for part in 0..2 { let mut x: Vec<f32> = v.iter().skip(2 + part).step_by(2).copied().collect(); x.sort_by(|a, b| a.total_cmp(b)); println!("{}: наименьшее {:.2}, среднее {:.2}, наибольшее {:.2}", ["чётные", "нечётные"][part], x[0], x[x.len() / 2], x[x.len() - 1]) }
    cost.sort_by(|a, b| a.total_cmp(b)); println!("проверка {:.2} мс, худшие {:.2}", cost[cost.len() / 2], cost[cost.len() * 95 / 100]);
    println!("{}", v.iter().take(24).map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(" "));
    Ok(())
}

/// Игра в 30 к/с в живом окне: --thirty видео звук
pub fn thirty(a: &[String]) {
    use crate::app::{run, Order};
    let (head, frames) = cut(&std::fs::read(&a[0]).unwrap(), true);
    let sound = crate::sound::ogg(&std::fs::read(&a[1]).unwrap());
    let (ports, _) = crate::mock::start(crate::mock::Feed { head, frames, sound, width: 1920, height: 1080, fps: 60.0, loss: 0, swap: false, pin: false, repeat: true });
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
        nap(2000);
        let _ = tx.send(Order::Mode(Mode::Fsr)); let _ = tx.send(Order::Way(std::env::var_os("LSFG").is_some()));
        for n in [1u32, 2, 3] { println!("-- генерация {n}"); let _ = tx.send(Order::Gen(n)); nap(3500); let _ = tx.send(Order::Numbers); nap(200); }
        if let Some(d) = std::env::var_os("SHOT") { let _ = tx.send(Order::Menu); nap(1200); let _ = tx.send(Order::Shot(d.to_string_lossy().into())); nap(400); }
        let _ = tx.send(Order::Quit);
    });
    if let Err(e) = run(Some(("127.0.0.1".parse().unwrap(), ports, crate::mock::paired(), false)), Some(rx), Default::default()) { println!("ошибка: {e}") }
}
