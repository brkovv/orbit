use super::*;
fn at() -> PathBuf {
    let d = std::env::temp_dir().join(format!("orbit-emu-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}
fn put(p: PathBuf, b: impl AsRef<[u8]>) -> PathBuf {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, b).unwrap();
    p
}
/// Образ диска: SYSTEM.CNF в корне и программа, при необходимости во вложенной папке
fn iso(cnf: &str, name: &str, exe: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 2048 * 30];
    let rec = |name: &[u8], at: u32, size: u32| {
        let n = 33 + name.len() + (name.len() + 1) % 2;
        let mut r = vec![0u8; n];
        r[0] = n as u8;
        r[2..6].copy_from_slice(&at.to_le_bytes());
        r[10..14].copy_from_slice(&size.to_le_bytes());
        r[32] = name.len() as u8;
        r[33..33 + name.len()].copy_from_slice(name);
        r
    };
    let v = 16 * 2048;
    b[v..v + 6].copy_from_slice(b"\x01CD001");
    b[v + 156..v + 156 + 34].copy_from_slice(&rec(b"\0", 20, 2048));
    let dir = [rec(b"\0", 20, 2048), rec(b"\x01", 20, 2048), rec(b"SYSTEM.CNF;1", 21, cnf.len() as u32), rec(format!("{name};1").as_bytes(), 22, exe.len() as u32)].concat();
    b[20 * 2048..20 * 2048 + dir.len()].copy_from_slice(&dir);
    b[21 * 2048..21 * 2048 + cnf.len()].copy_from_slice(cnf.as_bytes());
    b[22 * 2048..22 * 2048 + exe.len()].copy_from_slice(exe);
    b
}
fn raw(b: &[u8]) -> Vec<u8> {
    b.chunks(2048).flat_map(|c| [vec![0u8; 24], c.to_vec(), vec![0u8; 280]].concat()).collect()
}
#[test]
fn reads_discs() {
    let d = at();
    let elf = [b"\x7fELF".to_vec(), vec![7; 3000]].concat();
    let p = put(d.join("a.iso"), iso("BOOT2 = cdrom0:\\SLUS_206.22;1\r\nVER = 1.00\r\n", "SLUS_206.22", &elf));
    let s = Disc::open(&p).unwrap().read().unwrap();
    assert_eq!((s.console, s.serial.as_str()), (21, "SLUS-20622"));
    assert_eq!(s.hash, md5(&[b"SLUS_206.22", &elf]));
    // у PS1 размер программы берётся из её заголовка
    let mut exe = [b"PS-X EXE".to_vec(), vec![5; 6000]].concat();
    exe[28..32].copy_from_slice(&2048u32.to_le_bytes());
    put(d.join("Game (USA).bin"), raw(&iso("BOOT=cdrom:\\SLUS_007.07;1\n", "SLUS_007.07", &exe)));
    let p = put(d.join("Game (USA).cue"), "FILE \"Game (USA).bin\" BINARY\n  TRACK 01 MODE2/2352\n");
    let s = Disc::open(&p).unwrap().read().unwrap();
    assert_eq!((s.console, s.serial.as_str(), s.hash), (12, "SLUS-00707", md5(&[b"SLUS_007.07", &exe[..4096]])));
    assert!(Disc::open(&put(d.join("bios.bin"), vec![1; 90000])).is_none());
    assert_eq!(md5(&[b"abc"]), "900150983cd24fb0d6963f7d28e17f72");
    fs::remove_dir_all(d).unwrap();
}
#[test]
fn lists_games_of_every_emulator() {
    let d = at();
    let (ps1, ps2) = (iso("BOOT=cdrom:\\SLUS_007.07;1\n", "SLUS_007.07", b"PS-X EXE and some more bytes to have a size"), iso("BOOT2=cdrom0:\\SLES_512.03;1\n", "SLES_512.03", b"\x7fELF"));
    put(d.join("roms/Silent Hill (USA).cue"), "FILE \"Silent Hill (USA).bin\" BINARY\n");
    put(d.join("roms/Silent Hill (USA).bin"), raw(&ps1));
    put(d.join("roms/sub/Silent_Hill_2 [RUS].iso"), &ps2);
    put(d.join("roms/Long Game (Disc 2).chd"), vec![0; 2 << 20]);
    put(d.join("roms/Packed.chd"), vec![0; 2 << 20]);
    let duck = Found { kind: Duck, exe: "D:/e/duckstation-qt.exe".into(), base: d.join("duck"), dirs: vec![(d.join("roms"), 5)], ..Default::default() };
    let pc = Found { kind: Pcsx2, exe: "D:/e/pcsx2-qt.exe".into(), base: d.join("pc"), dirs: vec![(d.join("roms"), 5)], ..Default::default() };
    put(d.join("duck/playtime.dat"), "SLUS-00707                       39677                1760184320          \n");
    put(d.join("e/resources/GameIndex.yaml"), "# c\nSLES-51203:\n  name: \"Hill 2, The - Silent\"\n  region: \"PAL\"\n");
    let pc = Found { exe: d.join("e/pcsx2-qt.exe"), ..pc };
    std::env::set_var("ORBIT_DATA", d.join("data"));
    let mut v = discs(&[duck, pc], &[]);
    v.sort_by(|a, b| a.name.cmp(&b.name));
    let got: Vec<_> = v.iter().map(|e| (e.name.as_str(), e.source.as_str(), e.minutes, e.emu.as_ref().unwrap().serial.as_str())).collect();
    assert_eq!(got, [("Packed", "PlayStation", 0, ""), ("Silent Hill", "PlayStation", 661, "SLUS-00707"), ("The Hill 2 - Silent", "PlayStation 2", 0, "SLES-51203")]);
    assert!(v[1].emu.as_ref().unwrap().args().ends_with("Silent Hill (USA).cue\""));

    let sfo = |v: &[(&str, &str)]| {
        let (mut keys, mut data, mut idx) = (vec![], vec![], vec![]);
        for (k, x) in v {
            idx.extend((keys.len() as u16).to_le_bytes());
            idx.extend(0x204u16.to_le_bytes());
            for n in [x.len() as u32 + 1, x.len() as u32 + 1, data.len() as u32] {
                idx.extend(n.to_le_bytes())
            }
            keys.extend(k.bytes().chain([0]));
            data.extend(x.bytes().chain([0]));
        }
        let (a, b) = (20 + idx.len() as u32, 20 + idx.len() as u32 + keys.len() as u32);
        [b"\0PSF\x01\x01\0\0".to_vec(), a.to_le_bytes().to_vec(), b.to_le_bytes().to_vec(), (v.len() as u32).to_le_bytes().to_vec(), idx, keys, data].concat()
    };
    // PS3: игра на диске из games.yml, её набор трофеев лежит в dev_hdd0
    let g = d.join("discs/Uncharted/PS3_GAME");
    put(g.join("PARAM.SFO"), sfo(&[("CATEGORY", "DG"), ("TITLE", "Uncharted"), ("TITLE_ID", "BCES00065")]));
    put(g.join("USRDIR/EBOOT.BIN"), "x");
    put(g.join("PIC1.PNG"), "x");
    put(g.join("TROPDIR/NPWR00012_00/TROPHY.TRP"), "x");
    put(d.join("rpcs3/config/games.yml"), format!("BCES00065: {}/\n", d.join("discs/Uncharted").display()));
    let set = d.join("rpcs3/dev_hdd0/home/00000001/trophy/NPWR00012_00");
    put(set.join("TROPCONF.SFM"), "<!--Sce-Np-Trophy-Signature: 00--><trophyconf version=\"1.1\"><title-name>U</title-name><trophy id=\"000\" hidden=\"no\" ttype=\"P\" pid=\"-1\"><name>Платина</name><detail>Всё &amp; сразу</detail></trophy><trophy id=\"001\" hidden=\"yes\" ttype=\"S\" pid=\"000\"><name>Тайник</name><detail>Найти</detail></trophy></trophyconf>");
    put(set.join("TROP001.PNG"), "x");
    put(set.join("TROPUSR.DAT"), usr(&[(0, 0, 0), (1, 1, 1_700_000_000)]));
    let f = Found { kind: Rpcs3, base: d.join("rpcs3"), dirs: vec![(d.join("rpcs3/dev_hdd0"), 0)], ..Default::default() };
    let v = ps3(&f, &[]);
    assert_eq!((v.len(), v[0].name.as_str(), v[0].hero.is_file()), (1, "Uncharted", true));
    let a = info(&v[0]).ach;
    assert_eq!((a[0].name.as_str(), a[0].done, a[0].time, a[0].tier(), a[0].hidden), ("Тайник", true, 1_700_000_000, 1, true));
    assert_eq!((a[1].name.as_str(), a[1].desc.as_str(), a[1].done, a[1].tier()), ("Платина", "Всё & сразу", false, 3));
    assert_eq!(badge(&a[0].icon).unwrap(), set.join("TROP001.PNG"));

    // PS4: номер набора в npbind.dat, отметки в папке пользователя
    let g = d.join("ps4/CUSA00001");
    put(g.join("eboot.bin"), "x");
    put(g.join("sce_sys/param.sfo"), sfo(&[("CATEGORY", "gd"), ("TITLE", "Bloodborne"), ("TITLE_ID", "CUSA00001")]));
    put(g.join("sce_sys/npbind.dat"), b"\xd2\x94\x01\x00....NPWR05000_00....");
    put(d.join("ps4/CUSA00001-UPDATE/eboot.bin"), "x");
    put(d.join("ps4/CUSA00001-UPDATE/sce_sys/param.sfo"), sfo(&[("CATEGORY", "gp"), ("TITLE", "Bloodborne"), ("TITLE_ID", "CUSA00001")]));
    let xml = |s: &str| format!("<trophyconf><trophy id=\"0\" hidden=\"no\" ttype=\"G\" pid=\"0\"{s}><name>One</name><detail>Two</detail></trophy></trophyconf>");
    put(d.join("shad/trophy/NPWR05000_00/Xml/TROP.XML"), xml(""));
    put(d.join("shad/home/1/trophy/NPWR05000_00.xml"), xml(" unlockstate=\"true\" timestamp=\"1700000000\""));
    let f = Found { kind: Shad, base: d.join("shad"), dirs: vec![(d.join("ps4"), 2)], ..Default::default() };
    let v = ps4(&f, &[]);
    assert_eq!((v.len(), v[0].name.as_str()), (1, "Bloodborne"));
    let a = info(&v[0]).ach;
    assert_eq!((a.len(), a[0].done, a[0].time, a[0].tier()), (1, true, 1_700_000_000, 2));

    // Switch: обновления и дополнения не игры
    for n in ["AC [01006F8002326000][v0].nsp", "AC [01006F8002326800][v1].nsp", "AC [DLC] [01006F800232712C][v0].nsp"] {
        put(d.join("sw").join(n), "x");
    }
    put(d.join("sw/tool.nro"), "x");
    let f = Found { kind: Switch, dirs: vec![(d.join("sw"), 2)], ..Default::default() };
    let v = switch(&f, &[]);
    assert_eq!((v.len(), v[0].name.as_str()), (1, "AC"));
    fs::remove_dir_all(d).unwrap();
}
/// TROPUSR.DAT с таблицей состояний
fn usr(v: &[(u32, u32, i64)]) -> Vec<u8> {
    let mut b = 0x818F54ADu32.to_be_bytes().to_vec();
    b.extend([0, 0, 0, 0, 0, 0, 0, 1]);
    b.resize(0x30, 0);
    for n in [6, 0x60, 1, v.len() as u32] {
        b.extend(n.to_be_bytes())
    }
    b.extend(0x50u64.to_be_bytes());
    b.extend([0; 8]);
    for (id, on, time) in v {
        let from = b.len();
        for n in [6, 0x60, *id, 0, *id, *on, 0, 0] {
            b.extend(n.to_be_bytes())
        }
        for _ in 0..2 {
            b.extend((((time + 62_135_596_800) * 1_000_000) as u64).to_be_bytes())
        }
        b.resize(from + 0x70, 0)
    }
    b
}
#[test]
fn answer_of_the_site() {
    let v = serde_json::json!({"ID": 1, "NumDistinctPlayers": 200, "Achievements": {
        "9": {"ID": 9, "NumAwarded": 150, "Title": "Easy", "Description": "d", "BadgeName": "250336", "DisplayOrder": 2},
        "10": {"ID": 10, "NumAwarded": 8, "Title": "Hard", "BadgeName": "250337", "DisplayOrder": 5, "DateEarned": "2016-03-12 17:47:29", "DateEarnedHardcore": "2016-03-13 17:47:29"}}});
    let a = cheevos(&v);
    assert_eq!((a[0].name.as_str(), a[0].done, a[0].time, a[0].rarity, a[0].tier()), ("Hard", true, 1457804849, Some(4.), 2));
    assert_eq!((a[1].gray.as_str(), a[1].done, a[1].rarity), ("250336_lock.png", false, Some(75.)));
    assert!(cheevos(&serde_json::json!({"Achievements": []})).is_empty());
    assert_eq!(plain("Silent Hill 4: The Room"), plain("Silent Hill 4 The Room"));
}
#[test]
fn small_things() {
    assert_eq!([kind("c:\\x\\duckstation-qt-x64-releaseltcg.exe"), kind("c:\\pcsx2-qt.exe"), kind("c:\\pcsx2\\updater.exe"), kind("D:\\suyu.exe")], [Some(Duck), Some(Pcsx2), None, Some(Switch)]);
    let s = "[GameList]\r\nRecursivePaths = A\r\nRecursivePaths = B\r\n[Cheevos]\r\nEnabled = true\r\n";
    assert_eq!((ini(s, "GameList", "RecursivePaths"), ini(s, "Cheevos", "Enabled")), (vec!["A".to_string(), "B".into()], vec!["true".to_string()]));
    assert_eq!([title(Path::new("Silent Hill 4 The Room [RUS NTSC] [X].iso")), title(Path::new("(x).iso"))], ["Silent Hill 4 The Room", "(x)"]);
    assert!(later(Path::new("A (Disc 2).cue")) && !later(Path::new("A (Disc 1).cue")));
    assert!(good_key("abcdefABCDEF0123456789abcdef0123") && !good_key("a b") && good_user("Some_One") && !good_user("a&b=c"));
    // ключ на диске не лежит открытым текстом
    let b = seal(b"secret", true).unwrap();
    assert!(!b.windows(6).any(|w| w == b"secret"));
    assert_eq!(seal(&b, false).unwrap(), b"secret");
    // чужие имена значков не превращаются в адреса
    assert!(badge("../x.png").is_none() && badge("12/3.png").is_none());
}
#[test]
fn new_ones_are_told_once() {
    let a = |id: &str, done, time| Ach { id: id.into(), done, time, ..Default::default() };
    let mut w = Watch::default();
    assert!(w.sift(vec![a("1", true, 5000), a("2", false, 0)], 5000).is_empty(), "полученные раньше");
    assert_eq!(w.sift(vec![a("1", true, 5000), a("2", true, 5100), a("3", true, 100)], 5200).iter().map(|a| a.id.clone()).collect::<Vec<_>>(), ["2"]);
    assert!(w.sift(vec![a("2", true, 5100)], 5200).is_empty());
}
/// Настоящие эмуляторы этого компьютера, только чтение
#[test]
#[ignore]
fn this_computer() {
    let d = at();
    std::env::set_var("ORBIT_DATA", &d);
    let t = Instant::now();
    let v = find(&[], &[]);
    println!("за {:?}", t.elapsed());
    for f in found() {
        println!("{:?} {} игр {} нет {:?} достижения {:?} данные {}", f.kind, f.exe.display(), f.games, f.lost, f.ach, f.base.display())
    }
    for e in &v {
        println!("{} | {} | {:?}", e.name, e.source, e.emu)
    }
    for f in found().iter().filter(|f| f.kind.retro() > 0) {
        println!("{:#?}", noted(&f.base, f.kind == Duck))
    }
    fs::remove_dir_all(d).unwrap();
}
