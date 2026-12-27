#![cfg_attr(not(any(test, feature = "mock")), windows_subsystem = "windows")]
//! Orbit Play — игры с PS5 на компьютере. Протокол по открытому проекту chiaki-ng, поэтому лицензия AGPL-3.0.
#[path = "../../../src/backs.rs"] mod backs;
#[allow(dead_code)] #[path = "../../../src/gfx.rs"] mod gfx;
mod app; mod bits; mod crypt; mod ctrl; mod draw; mod fec; mod find; mod frames; mod gen; mod feel; mod lsfg; mod http; mod journal; mod keys; mod login; mod pad; mod play; mod proto; mod retry; mod sound; mod store; mod stream; mod video;
#[cfg(any(test, feature = "mock"))] mod mock;
#[cfg(feature = "mock")] mod probe;
fn main() {
    #[cfg(feature = "mock")]
    {
        let a: Vec<String> = std::env::args().skip(1).collect();
        if a.first().is_some_and(|x| x == "--probe") { if let Err(e) = probe::run(&a[1..]) { println!("ошибка: {e}") } return }
        if a.first().is_some_and(|x| x == "--mock") { return probe::fake(&a[1..]) }
        if a.first().is_some_and(|x| x == "--lost") { return probe::lost(&a[1..]) }
        if a.first().is_some_and(|x| x == "--smooth") { return probe::smooth(&a[1..]) }
        if a.first().is_some_and(|x| x == "--busy") { return probe::busy(&a[1..]) }
        if a.first().is_some_and(|x| x == "--clean") { if let Err(e) = probe::clean(&a[1..]) { println!("ошибка: {e}") } return }
        if a.first().is_some_and(|x| x == "--thirty") { return probe::thirty(&a[1..]) }
        if a.first().is_some_and(|x| x == "--slow") { return probe::slow(&a[1..]) }
        if a.first().is_some_and(|x| x == "--meet") { return probe::meet(&a[1..]) }
        if a.first().is_some_and(|x| x == "--looks") { return probe::looks(&a[1..]) }
        if a.first().is_some_and(|x| x == "--same") { if let Err(e) = probe::same(&a[1..]) { println!("ошибка: {e}") } return }
        if a.first().is_some_and(|x| x == "--gen") { if let Err(e) = probe::gen(&a[1..]) { println!("ошибка: {e}") } return }
        if a.first().is_some_and(|x| x == "--shot") { return probe::look(&a[1..]) }
    }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let _ = app::run(None, None, app::Asked::read(&a));
}
