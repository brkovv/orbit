# Orbit Play: откуда что взято

Orbit Play распространяется по лицензии [AGPL-3.0-only](LICENSE). Исходный код: https://github.com/brkovv/orbit/tree/main/remote/app

| Что | Где | Автор и лицензия |
| --- | --- | --- |
| Протокол Remote Play, таблицы ключей, проверочные данные | `src/crypt.rs`, `ctrl.rs`, `stream.rs`, `find.rs`, `fec.rs`, `bits.rs`, `login.rs`, `keys.rs`, `keys.bin`, `testdata/fec.bin`, `testdata/gmac.bin` | [chiaki-ng](https://github.com/streetpea/chiaki-ng), [AGPL-3.0-only-OpenSSL](licenses/AGPL-3.0-only-OpenSSL.txt). Переписано на Rust в декабре 2026 года |
| Свой способ строить кадры | `src/gen.hlsl` | Предложение Framegen к chiaki-ng (PR 904), AGPL-3.0. Перенесено на HLSL и изменено |
| Порядок проходов LSFG 4 | `src/lsfg.rs` | [LSFG4-VK](https://github.com/AreChen/LSFG4-VK), AreChen, [GPL-3.0-only](licenses/GPL-3.0.txt). Перенесено с Vulkan на Direct3D 11 |
| FSR 1.0 | `src/fsr.hlsl` | © Advanced Micro Devices, MIT, текст в начале файла |
| windows, windows-core, windows-numerics, serde, serde_json | `Cargo.toml` | MIT или Apache-2.0 |

Файлы Orbit `src/gfx.rs` и `src/backs.rs`, которые использует Orbit Play, тоже доступны по AGPL-3.0-only.

## Lossless Scaling

Модель LSFG 4 принадлежит автору [Lossless Scaling](https://store.steampowered.com/app/993090/). Её нет ни в этом репозитории, ни в готовой программе. Orbit Play читает её из копии, которую человек сам купил и установил в Steam. Не присылайте сюда `Lossless.dll` и файлы, извлечённые из неё.

Проект не связан с автором Lossless Scaling, Sony и NVIDIA и не одобрен ими.
