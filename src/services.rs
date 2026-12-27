//! Строгий режим: сторонние службы и задачи планировщика переводятся в запуск по требованию.
//! Исходное состояние каждой записано в HKLM (менять его может только администратор).
use crate::boot;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, Registry::*, Services::*, TaskScheduler::*, Variant::VARIANT},
    },
};

pub static STRICT: AtomicBool = AtomicBool::new(false);
pub static VPN: AtomicBool = AtomicBool::new(false);
const JOURNAL: &str = r"Software\Orbit\Parked";
const AUTO: u32 = 2;
const MANUAL: u32 = 3;
const OFF: u32 = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Class {
    Virus,
    Fan,
    Driver,
    Game,
    Net,
    Device,
    Extra,
    /// Необязательная часть Windows из списка SPARE
    System,
}
fn has(s: &str, v: &[&str]) -> bool {
    v.iter().any(|k| s.contains(k))
}
const VIRUS: &[&str] = &[
    "securityhealth", "defender", "\\eset\\", "eset security", "egui", "ekrn", "kaspersky", "avp.exe", "drweb", "avast", "\\avg\\",
    "bitdefender", "malwarebytes",
];
const FAN: &[&str] = &["fancontrol", "fan control", "speedfan", "argus monitor", "afterburner"];
const NET: &[&str] = &[
    "vpn", "clash", "dedproxy", "v2ray", "xray", "sing-box", "nekoray", "nekobox", "hiddify", "wireguard", "amnezia", "outline",
    "windscribe", "tailscale", "zerotier", "zapret", "winws", "goodbyedpi", "cloudflare warp", "\\happ\\", "happd",
];
const SOUND: &[&str] = &["realtek", "rtkaud", "ravcpl", "nahimic", "dolby", "ctfmon", "nvidia", "nvcontainer", "radeon", "amdrs", "orbit"];
/// Без них геймпад DualSense и похожие не видны играм
const PADS: &[&str] = &["ds4windows", "dualsense", "hidhide", "vigem", "xoutput"];
const DEVICE: &[&str] = &["armoury", "lghub", "logitech", "razer", "icue", "corsair", "steelseries", "hyperx", "synapse"];

/// Части самой Windows, без которых игры и программы работают. Всё, чего здесь нет, не трогается никогда.
/// Печать, звук, сеть, Bluetooth, ввод, уведомления, обновления и защита намеренно не вошли.
const SPARE: &[(&str, &str, &str)] = &[
    ("S:DiagTrack", "Отправка телеметрии", "Сведения об использовании компьютера для Microsoft"),
    ("S:WSearch", "Индексация файлов", "Без неё поиск файлов в Проводнике идёт дольше"),
    ("S:SysMain", "Предзагрузка программ", "Полезна для обычных дисков, на SSD почти незаметна"),
    ("S:InventorySvc", "Сбор списка программ", "Проверка совместимости для Microsoft"),
    ("S:PcaSvc", "Помощник по совместимости", "Предлагает режим совместимости старым программам"),
    ("S:whesvc", "Оценка работы Windows", "Фоновый сбор сведений о состоянии системы"),
    ("S:WSAIFabricSvc", "Функции ИИ в Windows", "Нужна Copilot и умным действиям"),
    ("S:MapsBroker", "Загрузка карт", "Нужна приложению «Карты»"),
    ("S:DoSvc", "Раздача обновлений", "Обновления всё равно скачиваются, служба включится сама"),
    ("S:StiSvc", "Сканеры и камеры", "Нужна для сканера"),
    ("S:TrkWks", "Слежение за ярлыками", "Исправляет ярлыки на перемещённые файлы"),
    ("S:DusmSvc", "Учёт трафика", "Страница «Использование данных» в параметрах"),
    ("R:Widgets", "Виджеты на панели задач", "Погода и новости. Исчезнут после следующего входа в Windows"),
    (r"T:\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser", "Проверка совместимости", "Надолго занимает диск и процессор"),
    (r"T:\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser Exp", "Проверка совместимости, дополнительная", "Надолго занимает диск и процессор"),
    (r"T:\Microsoft\Windows\Application Experience\ProgramDataUpdater", "Обновление сведений о программах", "Телеметрия"),
    (r"T:\Microsoft\Windows\Customer Experience Improvement Program\Consolidator", "Программа улучшения качества", "Телеметрия"),
    (r"T:\Microsoft\Windows\Customer Experience Improvement Program\UsbCeip", "Сведения о USB-устройствах", "Телеметрия"),
    (r"T:\Microsoft\Windows\Feedback\Siuf\DmClient", "Запрос отзывов", "Телеметрия"),
    (r"T:\Microsoft\Windows\Feedback\Siuf\DmClientOnScenarioDownload", "Запрос отзывов, загрузка", "Телеметрия"),
    (r"T:\Microsoft\Windows\Maps\MapsUpdateTask", "Обновление карт", "Нужна приложению «Карты»"),
    (r"T:\Microsoft\Windows\Maps\MapsToastTask", "Напоминания карт", "Нужна приложению «Карты»"),
    (r"T:\Microsoft\Windows\Windows Error Reporting\QueueReporting", "Отправка отчётов об ошибках", "Отчёты о сбоях для Microsoft"),
];
/// Понятное название и пояснение для части Windows
pub fn spare(id: &str) -> Option<(&'static str, &'static str)> {
    SPARE.iter().find(|s| s.0.eq_ignore_ascii_case(id)).map(|s| (s.1, s.2))
}
/// Правило Windows, выключающее виджеты для всех
const WIDGETS: (&str, &str) = (r"SOFTWARE\Policies\Microsoft\Dsh", "AllowNewsAndInterests");

/// Программа или запись автозапуска
pub fn class(s: &str) -> Class {
    let s = s.to_lowercase();
    if has(&s, VIRUS) {
        Class::Virus
    } else if has(&s, FAN) {
        Class::Fan
    } else if has(&s, NET) {
        Class::Net
    } else if has(&s, PADS) {
        Class::Game
    } else if has(&s, SOUND) {
        Class::Driver
    } else if has(&s, DEVICE) {
        Class::Device
    } else {
        Class::Extra
    }
}
/// Нельзя отключать и приостанавливать в текущем режиме
pub fn needed(s: &str) -> bool {
    match class(s) {
        Class::Extra => false,
        Class::Net => !STRICT.load(Ordering::Relaxed) || VPN.load(Ordering::Relaxed),
        Class::Device => !STRICT.load(Ordering::Relaxed),
        _ => true,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Raw {
    /// "S:имя" — служба, "T:\путь" — задача планировщика
    pub id: String,
    pub title: String,
    pub path: String,
    pub start: u32,
    pub delayed: bool,
    pub running: bool,
}
/// None — часть Windows, такую запись не показываем и не трогаем
fn sort(w: &Raw, win: &str) -> Option<Class> {
    if spare(&w.id).is_some() {
        return Some(Class::System);
    }
    let path = w.path.trim_start_matches(r"\\?\").to_lowercase();
    let all = format!("{} {} {path}", w.id.to_lowercase(), w.title.to_lowercase());
    if path.is_empty() {
        return None;
    }
    if path.starts_with(win) || path.starts_with("%systemroot%") || path.starts_with(r"\systemroot") {
        if has(&path, &["wallpaperservice"]) {
            return Some(Class::Extra);
        }
        if !path.contains("\\driverstore\\") {
            return None;
        }
        return Some(if has(&path, &["lamparray", "armoury"]) { Class::Device } else { Class::Driver });
    }
    if has(&path, &["gamingservices", "gameinput", "xboxservice", "easyanticheat", "battleye", "\\riot vanguard\\", "faceit", "\\steam\\"]) {
        return Some(Class::Game);
    }
    let c = class(&all);
    // приложение NVIDIA не драйвер: сам драйвер лежит в DriverStore
    Some(if c == Class::Driver && all.contains("nvidia") { Class::Extra } else { c })
}
pub fn hint(id: &str, path: &str) -> &'static str {
    let s = format!("{id} {path}").to_lowercase();
    for (k, v) in [
        ("adsk", "Нужна AutoCAD и другим программам Autodesk"),
        ("flexnet", "Лицензии AutoCAD и других платных программ"),
        ("clicktorun", "Нужна Word, Excel и другим программам Office"),
        ("wslservice", "Нужна для Linux и Docker в Windows"),
        ("usbipd", "USB-устройства для RuDesktop и Linux"),
        ("openai.codex", "Песочница Codex"),
        ("claude_", "Рабочая среда Claude"),
        ("apple mobile", "Связь с iPhone"),
        ("bonjour", "Поиск устройств Apple в сети"),
        ("nvcontainer", "Приложение NVIDIA: оверлей и запись экрана"),
        ("mystic", "Подсветка"),
        ("lightkeeper", "Подсветка"),
        ("lamparray", "Подсветка"),
        ("wallpaper", "Живые обои"),
        ("msi", "Фирменная программа материнской платы"),
        ("onscreen", "Программа монитора LG"),
        ("onedrive", "Синхронизация OneDrive"),
        ("updat", "Обновление программы"),
    ] {
        if s.contains(k) {
            return v;
        }
    }
    ""
}
#[derive(Clone, Debug)]
pub struct Item {
    pub raw: Raw,
    pub class: Class,
    pub parked: bool,
}
impl Item {
    /// Защита, вентиляторы, драйверы и игровые службы не отключаются никогда
    pub fn fixed(&self) -> bool {
        fixed(self.class)
    }
}
fn fixed(c: Class) -> bool {
    matches!(c, Class::Virus | Class::Fan | Class::Driver | Class::Game)
}

/// Доступ к системе. В тестах подменяется.
pub trait Host {
    fn list(&mut self) -> Vec<Raw>;
    fn set(&mut self, id: &str, start: u32, delayed: bool) -> bool;
    fn stop(&mut self, id: &str);
    fn run(&mut self, id: &str);
    fn saved(&mut self) -> Vec<(String, String)>;
    fn save(&mut self, id: &str, v: &str) -> bool;
    fn forget(&mut self, id: &str);
    /// Windows точно ответила, что такой службы или задачи больше нет
    fn gone(&mut self, id: &str) -> bool;
}
fn win() -> String {
    crate::catalog::var("WINDIR").to_string_lossy().to_lowercase() + "\\"
}
pub fn items(h: &mut impl Host) -> Vec<Item> {
    let (win, saved) = (win(), h.saved());
    let mut v: Vec<Item> = h
        .list()
        .into_iter()
        .filter_map(|raw| {
            let parked = saved.iter().any(|s| s.0 == raw.id);
            let class = sort(&raw, &win)?;
            (parked || raw.start == AUTO).then_some(Item { raw, class, parked })
        })
        .collect();
    v.sort_by_key(|i| (i.fixed(), i.class == Class::Net, i.class == Class::System, i.raw.id.starts_with('T'), i.raw.title.to_lowercase()));
    v
}
/// Приводит систему к списку: указанное отключено, всё остальное возвращено как было.
pub fn apply(h: &mut impl Host, park: &[String]) {
    let (win, saved) = (win(), h.saved());
    let all = h.list();
    for w in &all {
        let want = park.contains(&w.id) && sort(w, &win).is_some_and(|c| !fixed(c));
        let old = saved.iter().find(|s| s.0 == w.id).map(|s| s.1.clone());
        let idle = if w.id.starts_with('S') { MANUAL } else { OFF };
        if want {
            if w.start == AUTO {
                // запись исходного состояния обязательно раньше изменения
                if old.is_none() && !h.save(&w.id, &format!("{}|{}|{}", w.start, w.delayed as u8, w.running as u8)) {
                    continue;
                }
                if !h.set(&w.id, idle, false) {
                    if old.is_none() {
                        h.forget(&w.id)
                    }
                    continue;
                }
            } else if old.is_none() {
                continue;
            }
            if w.running {
                h.stop(&w.id)
            }
        } else if let Some(o) = old {
            let v: Vec<u32> = o.split('|').filter_map(|x| x.parse().ok()).collect();
            let [start, delayed, ran] = v[..] else { continue };
            if h.set(&w.id, start, delayed == 1) {
                if ran == 1 && !w.running {
                    h.run(&w.id)
                }
                h.forget(&w.id)
            }
        }
    }
    // программа удалена — запись больше не нужна
    for (id, _) in saved.iter().filter(|s| !all.iter().any(|w| w.id == s.0)) {
        // пустой список из-за сбоя не должен стирать журнал отката
        if h.gone(id) {
            h.forget(id)
        }
    }
}

pub struct Real;
struct Sc(SC_HANDLE);
impl Drop for Sc {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}
unsafe fn service(id: &str, access: u32) -> Option<Sc> {
    let m = Sc(OpenSCManagerW(None, None, SC_MANAGER_CONNECT).ok()?);
    OpenServiceW(m.0, &HSTRING::from(id.strip_prefix("S:")?), access).ok().map(Sc)
}
unsafe fn tasks() -> Result<ITaskService> {
    let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_ALL)?;
    let e = VARIANT::default();
    s.Connect(&e, &e, &e, &e)?;
    Ok(s)
}
fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let i = s.find(a)? + a.len();
    Some(&s[i..i + s[i..].find(b)?])
}
unsafe fn walk(f: &ITaskFolder, out: &mut Vec<Raw>) -> Result<()> {
    let list = f.GetTasks(0)?;
    for i in 1..=list.Count()? {
        let Ok(t) = list.get_Item(&VARIANT::from(i)) else { continue };
        let Ok(xml) = t.Xml() else { continue };
        let xml = xml.to_string();
        // без расписания или без программы задача сама не запускается
        let timed = between(&xml, "<Triggers>", "</Triggers>").is_some_and(|s| !s.trim().is_empty());
        let Some(cmd) = between(&xml, "<Command>", "</Command>").filter(|_| timed) else { continue };
        out.push(Raw {
            id: format!("T:{}", t.Path()?),
            title: t.Name()?.to_string(),
            path: boot::split(&cmd.replace("&quot;", "\"").replace("&amp;", "&")).0.replace('/', "\\"),
            start: if t.Enabled()?.as_bool() { AUTO } else { OFF },
            delayed: false,
            running: false,
        })
    }
    let sub = f.GetFolders(0)?;
    for i in 1..=sub.Count()? {
        let d = sub.get_Item(&VARIANT::from(i))?;
        if d.Path()?.to_string().to_lowercase() != "\\microsoft" {
            let _ = walk(&d, out);
        }
    }
    Ok(())
}
/// Задачи Windows из короткого списка
unsafe fn own(s: &ITaskService, out: &mut Vec<Raw>) {
    for (id, ..) in SPARE.iter().filter(|s| s.0.starts_with("T:")) {
        let Some((dir, name)) = id[2..].rsplit_once('\\') else { continue };
        let Ok(t) = s.GetFolder(&BSTR::from(dir)).and_then(|f| f.GetTask(&BSTR::from(name))) else { continue };
        let on = t.Enabled().is_ok_and(|v| v.as_bool());
        out.push(Raw { id: id.to_string(), title: name.into(), start: if on { AUTO } else { OFF }, ..Default::default() })
    }
}
unsafe fn services(out: &mut Vec<Raw>) -> Result<()> {
    let m = Sc(OpenSCManagerW(None, None, SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE)?);
    let (mut need, mut n) = (0, 0);
    // Windows принимает не больше 256 КБ
    let mut b = vec![0u64; 32768];
    let raw = std::slice::from_raw_parts_mut(b.as_mut_ptr().cast::<u8>(), b.len() * 8);
    EnumServicesStatusExW(
        m.0,
        SC_ENUM_PROCESS_INFO,
        SERVICE_WIN32,
        SERVICE_STATE_ALL,
        Some(raw),
        &mut need,
        &mut n,
        None,
        None,
    )?;
    for s in std::slice::from_raw_parts(b.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(), n as usize) {
        let name = s.lpServiceName.to_string().unwrap_or_default();
        let Ok(h) = OpenServiceW(m.0, s.lpServiceName, SERVICE_QUERY_CONFIG).map(Sc) else { continue };
        let mut c = [0u64; 1024];
        let q = c.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
        if QueryServiceConfigW(h.0, Some(q), 8192, &mut need).is_err() {
            continue;
        }
        let q = &*q;
        let mut d = SERVICE_DELAYED_AUTO_START_INFO::default();
        let db = std::slice::from_raw_parts_mut((&mut d as *mut SERVICE_DELAYED_AUTO_START_INFO).cast::<u8>(), size_of_val(&d));
        let _ = QueryServiceConfig2W(h.0, SERVICE_CONFIG_DELAYED_AUTO_START_INFO, Some(db), &mut need);
        out.push(Raw {
            id: format!("S:{name}"),
            title: s.lpDisplayName.to_string().unwrap_or(name),
            path: boot::split(&q.lpBinaryPathName.to_string().unwrap_or_default()).0,
            start: q.dwStartType.0,
            delayed: d.fDelayedAutostart.as_bool(),
            running: s.ServiceStatusProcess.dwCurrentState == SERVICE_RUNNING,
        })
    }
    Ok(())
}
unsafe fn task_on(id: &str, on: bool) -> Result<()> {
    let p = id.strip_prefix("T:").unwrap_or_default();
    let (dir, name) = p.rsplit_once('\\').unwrap_or(("", p));
    let f = tasks()?.GetFolder(&BSTR::from(if dir.is_empty() { "\\" } else { dir }))?;
    f.GetTask(&BSTR::from(name))?.SetEnabled(VARIANT_BOOL::from(on))
}
impl Host for Real {
    fn gone(&mut self, id: &str) -> bool {
        let lost = |e: Error, codes: &[u32]| codes.iter().any(|c| e.code() == HRESULT::from_win32(*c));
        if id.starts_with("R:") {
            return false;
        }
        unsafe {
            if let Some(p) = id.strip_prefix("T:") {
                let (dir, name) = p.rsplit_once('\\').unwrap_or(("", p));
                let Ok(s) = tasks() else { return false };
                let r = s.GetFolder(&BSTR::from(if dir.is_empty() { "\\" } else { dir })).and_then(|f| f.GetTask(&BSTR::from(name)));
                return r.is_err_and(|e| lost(e, &[2, 3]));
            }
            let Ok(m) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT).map(Sc) else { return false };
            let name = HSTRING::from(id.strip_prefix("S:").unwrap_or_default());
            match OpenServiceW(m.0, &name, SERVICE_QUERY_CONFIG) {
                Ok(h) => {
                    drop(Sc(h));
                    false
                }
                Err(e) => lost(e, &[1060]),
            }
        }
    }
    fn list(&mut self) -> Vec<Raw> {
        let mut v = vec![];
        unsafe {
            let _ = services(&mut v);
            let _ = tasks().and_then(|t| {
                walk(&t.GetFolder(&BSTR::from("\\"))?, &mut v)?;
                own(&t, &mut v);
                Ok(())
            });
            // если правило уже кем-то задано, оно не наше: такую запись не показываем
            let on = !boot::has_value(HKEY_LOCAL_MACHINE, WIDGETS.0, WIDGETS.1);
            if on || self.saved().iter().any(|s| s.0 == "R:Widgets") {
                v.push(Raw { id: "R:Widgets".into(), title: "Widgets".into(), start: if on { AUTO } else { OFF }, ..Default::default() })
            }
        }
        v
    }
    fn set(&mut self, id: &str, start: u32, delayed: bool) -> bool {
        unsafe {
            if id.starts_with("T:") {
                return task_on(id, start == AUTO).is_ok();
            }
            if id == "R:Widgets" {
                if start == AUTO {
                    boot::erase(HKEY_LOCAL_MACHINE, WIDGETS.0, WIDGETS.1);
                    return !boot::has_value(HKEY_LOCAL_MACHINE, WIDGETS.0, WIDGETS.1);
                }
                return boot::write_number(HKEY_LOCAL_MACHINE, WIDGETS.0, WIDGETS.1, 0);
            }
            let Some(h) = service(id, SERVICE_CHANGE_CONFIG) else { return false };
            let ok = ChangeServiceConfigW(
                h.0,
                ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
                SERVICE_START_TYPE(start),
                SERVICE_ERROR(SERVICE_NO_CHANGE),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .is_ok();
            if ok && start == AUTO {
                let d = SERVICE_DELAYED_AUTO_START_INFO { fDelayedAutostart: delayed.into() };
                let _ = ChangeServiceConfig2W(h.0, SERVICE_CONFIG_DELAYED_AUTO_START_INFO, Some((&d as *const SERVICE_DELAYED_AUTO_START_INFO).cast()));
            }
            ok
        }
    }
    fn stop(&mut self, id: &str) {
        unsafe {
            if let Some(h) = service(id, SERVICE_STOP) {
                let _ = ControlService(h.0, SERVICE_CONTROL_STOP, &mut SERVICE_STATUS::default());
            }
        }
    }
    fn run(&mut self, id: &str) {
        unsafe {
            if let Some(h) = service(id, SERVICE_START) {
                let _ = StartServiceW(h.0, None);
            }
        }
    }
    fn saved(&mut self) -> Vec<(String, String)> {
        unsafe {
            boot::names(HKEY_LOCAL_MACHINE, JOURNAL)
                .into_iter()
                .filter_map(|n| boot::read_str(HKEY_LOCAL_MACHINE, JOURNAL, &n).map(|v| (n, v)))
                .collect()
        }
    }
    fn save(&mut self, id: &str, v: &str) -> bool {
        unsafe { boot::write_text(HKEY_LOCAL_MACHINE, JOURNAL, id, v) }
    }
    fn forget(&mut self, id: &str) {
        unsafe { boot::erase(HKEY_LOCAL_MACHINE, JOURNAL, id) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fake {
        all: Vec<Raw>,
        log: Vec<(String, String)>,
        refuse: String,
        /// Windows не отдаёт список
        broken: bool,
        removed: Vec<String>,
    }
    impl Fake {
        fn at(&mut self, id: &str) -> &mut Raw {
            self.all.iter_mut().find(|r| r.id == id).unwrap()
        }
    }
    impl Host for Fake {
        fn list(&mut self) -> Vec<Raw> {
            if self.broken { vec![] } else { self.all.clone() }
        }
        fn gone(&mut self, id: &str) -> bool {
            self.removed.iter().any(|r| r == id)
        }
        fn set(&mut self, id: &str, start: u32, delayed: bool) -> bool {
            assert!(self.log.iter().any(|l| l.0 == id), "изменение без записи в журнал: {id}");
            if self.refuse == id {
                return false;
            }
            let r = self.at(id);
            (r.start, r.delayed) = (start, delayed);
            true
        }
        fn stop(&mut self, id: &str) {
            self.at(id).running = false
        }
        fn run(&mut self, id: &str) {
            self.at(id).running = true
        }
        fn saved(&mut self) -> Vec<(String, String)> {
            self.log.clone()
        }
        fn save(&mut self, id: &str, v: &str) -> bool {
            self.log.push((id.into(), v.into()));
            true
        }
        fn forget(&mut self, id: &str) {
            self.log.retain(|l| l.0 != id)
        }
    }
    fn raw(id: &str, path: &str, delayed: bool, running: bool) -> Raw {
        Raw { id: id.into(), title: id[2..].into(), path: path.into(), start: AUTO, delayed, running }
    }
    #[test]
    fn park_and_return() {
        let w = win();
        let first = vec![
            raw("S:ekrn", r"C:\Program Files\ESET\ESET Security\ekrn.exe", false, true),
            raw("T:\\FanControl", "FanControl", false, false),
            raw("S:NVDisplay", &format!(r"{w}System32\DriverStore\FileRepository\nv\NVDisplay.Container.exe"), false, true),
            raw("S:Dhcp", &format!(r"{w}system32\svchost.exe"), false, true),
            raw("S:Adsk", r"C:\Program Files\Autodesk\AdskLicensingService.exe", true, true),
            raw("S:Dead", r"C:\Program Files\Apple\Bonjour.exe", false, false),
            raw("S:DedProxyManager", r"C:\Program Files\DedProxy\bin\dedproxy.exe", false, true),
            raw("T:\\Upd", r"C:\Program Files\Skillbrains\Updater.exe", false, false),
            raw("S:Stubborn", r"C:\x\stubborn.exe", false, true),
            raw("S:DiagTrack", &format!(r"{w}system32\svchost.exe"), false, true),
            raw("S:diagtrack2", &format!(r"{w}system32\svchost.exe"), false, true),
            raw("S:Spooler", &format!(r"{w}system32\spoolsv.exe"), false, true),
            raw("T:\\Microsoft\\Windows\\Maps\\MapsToastTask", "", false, false),
            raw("T:\\Microsoft\\Windows\\Defrag\\ScheduledDefrag", "", false, false),
            raw("R:Widgets", "", false, false),
        ];
        let mut h = Fake { all: first.clone(), refuse: "S:Stubborn".into(), ..Default::default() };
        assert!(!items(&mut h).iter().any(|i| i.raw.id == "S:Dhcp"), "службы Windows не показываются");
        // просим отключить вообще всё: защита, вентиляторы, драйвер и Windows должны уцелеть
        let everything: Vec<String> = first.iter().map(|r| r.id.clone()).collect();
        apply(&mut h, &everything);
        for id in ["S:ekrn", "T:\\FanControl", "S:NVDisplay", "S:Dhcp", "S:Stubborn", "S:diagtrack2", "S:Spooler", "T:\\Microsoft\\Windows\\Defrag\\ScheduledDefrag"] {
            assert_eq!(*h.at(id), *first.iter().find(|r| r.id == id).unwrap(), "{id}");
        }
        for id in ["S:Adsk", "S:Dead", "S:DedProxyManager", "S:DiagTrack"] {
            assert!(h.at(id).start == MANUAL && !h.at(id).running, "{id}");
        }
        for id in ["T:\\Upd", "T:\\Microsoft\\Windows\\Maps\\MapsToastTask", "R:Widgets"] {
            assert_eq!(h.at(id).start, OFF, "{id}");
        }
        assert_eq!(h.log.len(), 7);
        // обновление программы снова включило службу: повторное применение не портит журнал
        (h.at("S:Adsk").start, h.at("S:Adsk").running) = (AUTO, true);
        apply(&mut h, &everything);
        assert!(h.at("S:Adsk").start == MANUAL && h.log.len() == 7);
        // сбой чтения списка не стирает журнал, а удалённая программа из него уходит
        h.broken = true;
        apply(&mut h, &[]);
        assert_eq!(h.log.len(), 7);
        h.broken = false;
        h.log.push(("S:Old".into(), "2|0|1".into()));
        h.removed.push("S:Old".into());
        apply(&mut h, &everything);
        assert_eq!(h.log.len(), 7);
        // исключение для прокси, затем полный возврат
        let rest: Vec<String> = everything.iter().filter(|s| *s != "S:DedProxyManager").cloned().collect();
        apply(&mut h, &rest);
        assert!(h.at("S:DedProxyManager").running && h.at("S:Adsk").start == MANUAL);
        apply(&mut h, &[]);
        assert_eq!(h.all, first, "после возврата всё должно быть в точности как раньше");
        assert!(h.log.is_empty());
    }
    /// Только чтение: что программа видит на этом компьютере
    #[test]
    fn this_computer() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let t = std::time::Instant::now();
        let v = items(&mut Real);
        println!("{} записей за {:?}", v.len(), t.elapsed());
        for i in &v {
            println!("{:?}\t{}\t{}\t{}", i.class, i.raw.id, i.raw.path, hint(&i.raw.id, &i.raw.path));
        }
        // остановленную вручную службу список не показывает, поэтому проверяется только её класс
        assert!(!v.is_empty() && v.iter().filter(|i| i.raw.id == "S:DiagTrack").all(|i| i.class == Class::System));
        // защита, обновления, сеть, звук, печать и ввод не попадают в список ни под каким видом
        for id in ["WinDefend", "wuauserv", "Dhcp", "Dnscache", "Audiosrv", "BFE", "mpssvc", "Spooler", "bthserv", "TextInputManagementService", "WlanSvc", "EventLog", "Schedule"] {
            assert!(spare(&format!("S:{id}")).is_none() && !v.iter().any(|i| i.raw.id == format!("S:{id}")), "{id}");
        }
        assert!(v.iter().any(|i| i.raw.id.starts_with("S:")), "список служб пуст");
        assert!(v.iter().any(|i| i.raw.id.starts_with("T:")), "список задач пуст");
        for id in ["S:OrbitNoSuchService", "T:\\OrbitNoSuchTask", "T:\\OrbitNoSuchDir\\x"] {
            assert!(Real.gone(id), "{id}");
        }
        assert!(v.iter().all(|i| !Real.gone(&i.raw.id)));
    }
}
