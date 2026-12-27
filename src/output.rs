//! Экран и звук: выбор главного монитора, частоты, HDR и устройства вывода. Здесь же профили игр.
use crate::catalog::{dir, Profile};
use std::fs;
use windows::{
    core::*,
    Win32::{
        Devices::Display::*,
        Graphics::Gdi::*,
        Media::Audio::*,
        System::Com::{StructuredStorage::*, *},
    },
};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Screen {
    /// Постоянный путь монитора: не меняется при перестановке
    pub id: String,
    pub name: String,
    pub gdi: String,
    pub w: u32,
    pub h: u32,
    pub hz: u32,
    pub main: bool,
    pub hdr: Option<bool>,
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Speaker {
    pub id: String,
    pub name: String,
    pub main: bool,
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Outputs {
    pub screens: Vec<Screen>,
    pub speakers: Vec<Speaker>,
    /// Подключены, но выключены в Windows
    pub off: usize,
    /// Частоты главного экрана при текущем разрешении
    pub rates: Vec<u32>,
}
impl Outputs {
    pub fn read() -> Self {
        unsafe {
            let screens = screens();
            let rates = screens.iter().find(|s| s.main).map(|s| rates(s)).unwrap_or_default();
            Self { off: idle(&screens), screens, speakers: speakers().unwrap_or_default(), rates }
        }
    }
    pub fn screen(&self) -> Option<&Screen> {
        self.screens.iter().find(|s| s.main)
    }
    pub fn speaker(&self) -> Option<&Speaker> {
        self.speakers.iter().find(|s| s.main)
    }
}
fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}
/// Полное расположение мониторов: им же возвращают всё как было
#[derive(Clone)]
pub struct Layout(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>);
impl Layout {
    unsafe fn get(flags: QUERY_DISPLAY_CONFIG_FLAGS) -> Option<Self> {
        for _ in 0..3 {
            let (mut a, mut b) = (0, 0);
            if GetDisplayConfigBufferSizes(flags, &mut a, &mut b).0 != 0 {
                return None;
            }
            let mut p = vec![DISPLAYCONFIG_PATH_INFO::default(); a as usize];
            let mut m = vec![DISPLAYCONFIG_MODE_INFO::default(); b as usize];
            match QueryDisplayConfig(flags, &mut a, p.as_mut_ptr(), &mut b, m.as_mut_ptr(), None).0 {
                0 => {
                    p.truncate(a as usize);
                    m.truncate(b as usize);
                    return Some(Self(p, m));
                }
                // между двумя вызовами подключили монитор
                122 => continue,
                _ => return None,
            }
        }
        None
    }
    pub fn now() -> Option<Self> {
        unsafe { Self::get(QDC_ONLY_ACTIVE_PATHS) }
    }
    /// То же расположение, но главным становится другой монитор
    fn with_main(&self, id: &str) -> Option<Self> {
        let mut out = self.clone();
        unsafe {
            let p = self.0.iter().find(|p| target(p).0 == id)?;
            let at = p.sourceInfo.Anonymous.modeInfoIdx as usize;
            let pos = self.1.get(at).filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)?.Anonymous.sourceMode.position;
            for m in out.1.iter_mut().filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) {
                m.Anonymous.sourceMode.position.x -= pos.x;
                m.Anonymous.sourceMode.position.y -= pos.y;
            }
        }
        Some(out)
    }
    fn set(&self, how: SET_DISPLAY_CONFIG_FLAGS) -> bool {
        unsafe { SetDisplayConfig(Some(&self.0), Some(&self.1), how | SDC_USE_SUPPLIED_DISPLAY_CONFIG) == 0 }
    }
    pub fn apply(&self) -> bool {
        self.set(SDC_APPLY | SDC_SAVE_TO_DATABASE | SDC_ALLOW_CHANGES)
    }
}
/// Путь и имя монитора
unsafe fn target(p: &DISPLAYCONFIG_PATH_INFO) -> (String, String) {
    let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    t.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
    t.header.size = size_of_val(&t) as u32;
    t.header.adapterId = p.targetInfo.adapterId;
    t.header.id = p.targetInfo.id;
    if DisplayConfigGetDeviceInfo(&mut t.header) != 0 {
        return Default::default();
    }
    (text(&t.monitorDevicePath), text(&t.monitorFriendlyDeviceName))
}
unsafe fn mode(gdi: &str) -> Option<DEVMODEW> {
    let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    EnumDisplaySettingsW(&HSTRING::from(gdi), ENUM_CURRENT_SETTINGS, &mut m).as_bool().then_some(m)
}
unsafe fn screens() -> Vec<Screen> {
    let Some(l) = Layout::now() else { return vec![] };
    let mut v: Vec<Screen> = vec![];
    for p in &l.0 {
        let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        s.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        s.header.size = size_of_val(&s) as u32;
        s.header.adapterId = p.sourceInfo.adapterId;
        s.header.id = p.sourceInfo.id;
        if DisplayConfigGetDeviceInfo(&mut s.header) != 0 {
            continue;
        }
        let gdi = text(&s.viewGdiDeviceName);
        let Some(m) = mode(&gdi) else { continue };
        let (id, name) = target(p);
        let pos = m.Anonymous1.Anonymous2.dmPosition;
        v.push(Screen {
            id,
            name: if name.is_empty() { "Встроенный экран".into() } else { name },
            gdi,
            w: m.dmPelsWidth,
            h: m.dmPelsHeight,
            hz: m.dmDisplayFrequency,
            main: pos.x == 0 && pos.y == 0,
            hdr: hdr(p),
        })
    }
    v
}
/// Сколько мониторов подключено, но не показывает рабочий стол
unsafe fn idle(on: &[Screen]) -> usize {
    let Some(l) = Layout::get(QDC_ALL_PATHS) else { return 0 };
    let mut ids: Vec<String> = l.0.iter().filter(|p| p.targetInfo.targetAvailable.as_bool()).map(|p| target(p).0).filter(|s| !s.is_empty()).collect();
    ids.sort();
    ids.dedup();
    ids.iter().filter(|i| !on.iter().any(|s| s.id == **i)).count()
}
unsafe fn rates(s: &Screen) -> Vec<u32> {
    let (mut v, mut n) = (vec![], 0);
    let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    while EnumDisplaySettingsW(&HSTRING::from(&s.gdi), ENUM_DISPLAY_SETTINGS_MODE(n), &mut m).as_bool() {
        if (m.dmPelsWidth, m.dmPelsHeight) == (s.w, s.h) && m.dmDisplayFrequency >= 48 {
            v.push(m.dmDisplayFrequency)
        }
        n += 1
    }
    v.sort();
    v.dedup();
    v
}
/// Делает монитор главным. Возвращает прежнее расположение.
pub fn set_main(id: &str) -> Option<Layout> {
    let old = Layout::now()?;
    old.with_main(id)?.apply().then_some(old)
}
/// Включает все подключённые мониторы
pub fn all_on() -> Option<Layout> {
    let old = Layout::now()?;
    unsafe { SetDisplayConfig(None, None, SDC_APPLY | SDC_TOPOLOGY_EXTEND) == 0 }.then_some(old)
}
/// Временная частота: сама возвращается, когда Orbit закрывается
fn set_rate(s: &Screen, hz: Option<u32>, how: CDS_TYPE) -> bool {
    unsafe {
        let dev = HSTRING::from(&s.gdi);
        let Some(hz) = hz else {
            return ChangeDisplaySettingsExW(&dev, None, None, CDS_TYPE(0), None) == DISP_CHANGE_SUCCESSFUL;
        };
        let Some(mut m) = mode(&s.gdi) else { return false };
        m.dmDisplayFrequency = hz;
        m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
        ChangeDisplaySettingsExW(&dev, Some(&m), None, how, None) == DISP_CHANGE_SUCCESSFUL
    }
}

// ---------- HDR ----------
/// Windows 11 24H2 и новее отделяет HDR от широкого цвета: отдельные запросы 15 и 16
#[repr(C)]
#[derive(Default)]
struct Color2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    bits: u32,
    rest: [u32; 3],
}
#[repr(C)]
#[derive(Default)]
struct Flag {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    bits: u32,
}
unsafe fn head<T>(h: &mut DISPLAYCONFIG_DEVICE_INFO_HEADER, kind: i32, p: &DISPLAYCONFIG_PATH_INFO) {
    *h = DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind),
        size: size_of::<T>() as u32,
        adapterId: p.targetInfo.adapterId,
        id: p.targetInfo.id,
    }
}
/// Включён ли HDR; None — монитор его не умеет
unsafe fn hdr(p: &DISPLAYCONFIG_PATH_INFO) -> Option<bool> {
    let mut c = Color2::default();
    head::<Color2>(&mut c.header, 15, p);
    if DisplayConfigGetDeviceInfo(&mut c.header) == 0 {
        return (c.bits >> 4 & 1 == 1).then_some(c.bits >> 5 & 1 == 1);
    }
    let mut c = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
    head::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(&mut c.header, 9, p);
    if DisplayConfigGetDeviceInfo(&mut c.header) != 0 {
        return None;
    }
    let bits = c.Anonymous.value;
    (bits & 1 == 1).then_some(bits >> 1 & 1 == 1)
}
fn set_hdr(id: &str, on: bool) -> bool {
    unsafe {
        let Some(l) = Layout::now() else { return false };
        let Some(p) = l.0.iter().find(|p| target(p).0 == id) else { return false };
        [16, 10].into_iter().any(|kind| {
            let mut f = Flag { bits: on as u32, ..Default::default() };
            head::<Flag>(&mut f.header, kind, p);
            DisplayConfigSetDeviceInfo(&f.header) == 0
        })
    }
}

// ---------- звук ----------
unsafe fn speakers() -> Result<Vec<Speaker>> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let id = |d: &IMMDevice| -> Result<String> {
        let p = d.GetId()?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        Ok(s)
    };
    let main = e.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| id(&d)).unwrap_or_default();
    let list = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
    let key = windows::Win32::Foundation::PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    let mut v = vec![];
    for n in 0..list.GetCount()? {
        let d = list.Item(n)?;
        let id = id(&d)?;
        let value = d.OpenPropertyStore(STGM_READ)?.GetValue(&key)?;
        let p = PropVariantToStringAlloc(&value)?;
        let name = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        v.push(Speaker { main: id == main, id, name })
    }
    v.sort_by_key(|s| s.name.to_lowercase());
    Ok(v)
}
/// Меняет устройство вывода по умолчанию, как это делает окно «Звук»
pub fn set_speaker(id: &str) -> bool {
    type Query = unsafe extern "system" fn(*mut std::ffi::c_void, *const GUID, *mut *mut std::ffi::c_void) -> HRESULT;
    type Set = unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT;
    type Free = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
    const CLASS: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const POLICY: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    unsafe {
        let Ok(u) = CoCreateInstance::<_, IUnknown>(&CLASS, None, CLSCTX_ALL) else { return false };
        let raw = u.as_raw();
        let mut p = std::ptr::null_mut();
        let query: Query = std::mem::transmute(*(*(raw as *const *const usize)));
        if query(raw, &POLICY, &mut p).is_err() || p.is_null() {
            return false;
        }
        let table = *(p as *const *const usize);
        let set: Set = std::mem::transmute(*table.add(13));
        let free: Free = std::mem::transmute(*table.add(2));
        let name = HSTRING::from(id);
        let ok = [eConsole, eMultimedia, eCommunications].into_iter().all(|r| set(p, PCWSTR(name.as_ptr()), r).is_ok());
        free(p);
        ok
    }
}

// ---------- профиль игры ----------
/// Что было до запуска игры. Хранится и в файле: после сбоя Orbit вернёт это при следующем запуске.
#[derive(Default, Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Before {
    volume: Option<i32>,
    speaker: Option<String>,
    /// Монитор и был ли на нём HDR
    hdr: Option<(String, bool)>,
    #[serde(skip)]
    rate: Option<Screen>,
}
fn journal() -> std::path::PathBuf {
    dir().join("before.json")
}
impl Before {
    /// Что именно нужно поменять ради профиля: то, что уже стоит, не трогаем
    fn plan(p: &Profile, o: &Outputs, level: i32) -> Self {
        let mut b = Self::default();
        let Some(s) = o.screen() else { return b };
        if p.hz.is_some_and(|hz| hz != s.hz && o.rates.contains(&hz)) {
            b.rate = Some(s.clone())
        }
        if let (Some(want), Some(now)) = (p.hdr, s.hdr) {
            if want != now {
                b.hdr = Some((s.id.clone(), now))
            }
        }
        if let (Some(want), Some(now)) = (&p.speaker, o.speaker()) {
            if *want != now.id && o.speakers.iter().any(|x| x.id == *want) {
                b.speaker = Some(now.id.clone())
            }
        }
        if p.volume.is_some_and(|v| v != level) && level >= 0 {
            b.volume = Some(level)
        }
        b
    }
    pub fn apply(&mut self, p: &Profile) {
        self.restore();
        if *p == Profile::default() {
            return;
        }
        let level = unsafe { crate::system::volume(-1) }.map_or(-1, |v| v.0);
        let mut b = Self::plan(p, &Outputs::read(), level);
        // громкость у каждого устройства своя: при смене устройства прежнюю запоминать не с чего
        if b.speaker.is_some() {
            b.volume = None
        }
        if b == Self::default() && p.volume.is_none() {
            return;
        }
        let _ = fs::create_dir_all(dir());
        let _ = fs::write(journal(), serde_json::to_vec(&b).unwrap_or_default());
        if let (Some(s), Some(hz)) = (&b.rate, p.hz) {
            set_rate(s, Some(hz), CDS_FULLSCREEN);
        }
        if let (Some((id, _)), Some(on)) = (&b.hdr, p.hdr) {
            set_hdr(id, on);
        }
        if let (Some(_), Some(id)) = (&b.speaker, &p.speaker) {
            set_speaker(id);
        }
        if let Some(v) = p.volume {
            unsafe {
                if b.speaker.is_some() {
                    b.volume = crate::system::volume(-1).ok().map(|x| x.0);
                    let _ = fs::write(journal(), serde_json::to_vec(&b).unwrap_or_default());
                }
                let _ = crate::system::volume(v);
            }
        }
        *self = b
    }
    pub fn restore(&mut self) {
        let b = std::mem::take(self);
        if b == Self::default() {
            return;
        }
        // сначала громкость того устройства, на котором её меняли
        if let Some(v) = b.volume {
            unsafe {
                let _ = crate::system::volume(v);
            }
        }
        if let Some(id) = &b.speaker {
            set_speaker(id);
        }
        if let Some((id, on)) = &b.hdr {
            set_hdr(id, *on);
        }
        if let Some(s) = &b.rate {
            set_rate(s, None, CDS_TYPE(0));
        }
        let _ = fs::remove_file(journal());
    }
    pub fn recover() {
        if let Some(mut b) = fs::read(journal()).ok().and_then(|b| serde_json::from_slice::<Self>(&b).ok()) {
            b.restore()
        }
        let _ = fs::remove_file(journal());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Ничего не переключает: Windows только проверяет, приняла бы она такие настройки
    #[test]
    fn windows_accepts_our_requests() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let o = Outputs::read();
        let s = o.screen().expect("есть главный экран").clone();
        assert!(o.rates.contains(&s.hz), "{:?}", o.rates);
        let old = Layout::now().unwrap();
        for x in &o.screens {
            assert!(old.with_main(&x.id).unwrap().set(SDC_VALIDATE | SDC_ALLOW_CHANGES), "{}", x.name);
        }
        for hz in &o.rates {
            assert!(set_rate(&s, Some(*hz), CDS_TEST), "{hz}");
        }
        // то же самое устройство по умолчанию: для пользователя ничего не меняется
        if let Some(x) = o.speaker() {
            assert!(set_speaker(&x.id));
            assert_eq!(Outputs::read().speaker(), Some(x));
        }
        println!("{o:#?}");
    }
    #[test]
    fn profile_changes_only_what_differs() {
        let s = Screen { id: "A".into(), hz: 144, main: true, hdr: Some(false), ..Default::default() };
        let v = |id: &str, main| Speaker { id: id.into(), name: id.into(), main };
        let o = Outputs { screens: vec![s.clone()], speakers: vec![v("x", true), v("y", false)], off: 0, rates: vec![60, 144] };
        assert_eq!(Before::plan(&Profile::default(), &o, 40), Before::default());
        let same = Profile { hz: Some(144), hdr: Some(false), volume: Some(40), speaker: Some("x".into()), ..Default::default() };
        assert_eq!(Before::plan(&same, &o, 40), Before::default());
        // отключённое устройство и частота, которой нет у экрана, пропускаются
        let gone = Profile { hz: Some(240), speaker: Some("z".into()), ..Default::default() };
        assert_eq!(Before::plan(&gone, &o, 40), Before::default());
        let p = Profile { hz: Some(60), hdr: Some(true), volume: Some(70), speaker: Some("y".into()), ..Default::default() };
        let b = Before::plan(&p, &o, 40);
        assert_eq!((b.volume, b.speaker.as_deref(), b.hdr.clone(), b.rate.clone()), (Some(40), Some("x"), Some(("A".into(), false)), Some(s)));
        let t: Before = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
        assert_eq!((t.volume, &t.speaker, &t.hdr), (b.volume, &b.speaker, &b.hdr));
    }
}
