// Таблицы протокола Remote Play из chiaki-ng (lib/src/rpcrypt.c), AGPL-3.0-only-OpenSSL.
static ALL: &[u8] = include_bytes!("keys.bin");
pub fn a4() -> &'static [u8] { &ALL[0..3584] }
pub fn a5() -> &'static [u8] { &ALL[3584..7168] }
pub fn b4() -> &'static [u8] { &ALL[7168..10752] }
pub fn b5() -> &'static [u8] { &ALL[10752..14336] }
pub fn r4() -> &'static [u8] { &ALL[14336..14848] }
pub fn r5() -> &'static [u8] { &ALL[14848..15360] }
pub fn e4() -> &'static [u8] { &ALL[15360..15872] }
pub fn e5() -> &'static [u8] { &ALL[15872..16384] }
