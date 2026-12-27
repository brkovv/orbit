<p align="center"><img src="docs/img/banner.svg" alt="Orbit. Ваш компьютер. Теперь консоль." width="100%"></p>

<p align="center">Игры, программы и достижения с дивана и с геймпада.<br>Один файл на 6 МБ, целиком на Rust.</p>

<p align="center">
  <a href="../../releases/latest"><img src="docs/img/btn-get.svg" alt="Скачать для Windows" height="46"></a>&nbsp;
  <a href="docs/Инструкция.txt"><img src="docs/img/btn-help.svg" alt="Инструкция" height="46"></a>&nbsp;
  <a href="../../raw/main/docs/orbit-trailer.mp4"><img src="docs/img/btn-film.svg" alt="Трейлер в Full HD" height="46"></a>
</p>

https://github.com/user-attachments/assets/391d2485-5796-44a4-b3c7-a22baa680c4e

## Шесть тем

Меняется не только главный экран. У каждой темы свои библиотека, настройки, меню поверх игры и второй экран.

<table>
  <tr>
    <td width="50%"><img src="docs/img/cards.jpg" alt="Тема Карточки"><br><b>Карточки</b></td>
    <td width="50%"><img src="docs/img/console.jpg" alt="Тема Консоль"><br><b>Консоль</b></td>
  </tr>
  <tr>
    <td><img src="docs/img/ps5.jpg" alt="Тема в духе PlayStation 5"><br><b>В духе PlayStation 5</b></td>
    <td><img src="docs/img/ps3.jpg" alt="Тема в духе PlayStation 3"><br><b>В духе PlayStation 3</b></td>
  </tr>
  <tr>
    <td><img src="docs/img/x360.jpg" alt="Тема в духе Xbox 360"><br><b>В духе Xbox 360</b></td>
    <td><img src="docs/img/ps2.jpg" alt="Тема в духе PlayStation 2"><br><b>В духе PlayStation 2</b></td>
  </tr>
</table>

## Меню поверх игры

Кнопка PS или Xbox открывает меню, не закрывая игру. В нём громкость каждой программы, переключение между запущенным, музыка, показатели компьютера, снимки и последние 30 секунд игры.

<table>
  <tr>
    <td width="50%"><img src="docs/img/menu-ps5.jpg" alt="Меню поверх игры в духе PlayStation 5"></td>
    <td width="50%"><img src="docs/img/menu-360.jpg" alt="Меню поверх игры в духе Xbox 360"></td>
  </tr>
</table>

## Гайд на втором экране

Create + треугольник (View + Y) переводит геймпад на соседний монитор и обратно. Прохождения, карты, видео и поиск открываются рядом с игрой, без клавиатуры и мыши.

<img src="docs/img/guide.jpg" alt="Игра на одном мониторе, гайд на другом" width="100%">

## PS5 на экране компьютера

**Orbit Play** показывает игры с вашей PS5 по домашней сети и запускается прямо из Orbit. Увеличение картинки через FSR или NVIDIA RTX, генерация до 240 кадров, вибрация и упругие курки DualSense.

Кадры строит сам Orbit или LSFG 4. Для LSFG 4 нужна своя копия [Lossless Scaling](https://store.steampowered.com/app/993090/) из Steam: в Orbit её нет, он только подключается к установленной. Подробнее: [remote/app](remote/app/README.md).

## Достижения и коробки

<table>
  <tr>
    <td width="50%"><img src="docs/img/toasts.jpg" alt="Уведомления о достижениях в разных стилях"></td>
    <td width="50%"><img src="docs/img/box.jpg" alt="Игра в чёрной пластиковой коробке"></td>
  </tr>
  <tr>
    <td valign="top">Steam, RetroAchievements, трофеи PS3 и PS4. Уведомления в семи стилях.</td>
    <td valign="top">В теме PlayStation 2 игры лежат в чёрных коробках. Выбранная поворачивается и приоткрывается.</td>
  </tr>
</table>

## И ещё

<table>
  <tr><td width="24%"><b>Библиотека</b></td><td>Steam, Epic, GOG, EA, Ubisoft, Battle.net, Xbox</td></tr>
  <tr><td width="24%"><b>Магазин Steam</b></td><td>Скидки, поиск, цены и установка игр без окон Steam</td></tr>
  <tr><td><b>Epic Games</b></td><td>Магазин и бесплатные игры недели на сайте Epic внутри Orbit, установка через его лаунчер</td></tr>
  <tr><td><b>Spotify</b></td><td>Поиск, плейлисты и управление музыкой. Нужны Premium и свой Client ID</td></tr>
  <tr><td><b>Тачпад DualSense</b></td><td>Работает как мышь в меню и на рабочем столе</td></tr>
  <tr><td width="24%"><b>Эмуляторы</b></td><td>DuckStation, PCSX2, RPCS3, shadPS4, Switch</td></tr>
  <tr><td width="24%"><b>Второй экран</b></td><td>Игра, ближайшие достижения, музыка и нагрузка компьютера</td></tr>
  <tr><td width="24%"><b>Меньше лишнего</b></td><td>Во время игры фоновые программы приостанавливаются</td></tr>
  <tr><td width="24%"><b>Нагрузка</b></td><td>Около 0,1 % одного ядра во время игры. Замер на 28-поточном процессоре, без гайда и второго экрана</td></tr>
</table>

## Запуск

1. Скачайте архив из [раздела Releases](../../releases/latest) и распакуйте в любую папку.
2. Откройте `Orbit.exe`. Нужна Windows 10 или 11, 64 бита.

> [!NOTE]
> Файл не подписан, поэтому SmartScreen может показать предупреждение.

> [!WARNING]
> Режимы «Orbit вместо рабочего стола» и «Строгий режим» меняют настройки Windows. Они выключены, пока вы не включите их сами. Сначала прочитайте [инструкцию](docs/Инструкция.txt): там написано, как всё вернуть.

## Сборка

Нужны Rust с целью `x86_64-pc-windows-gnu` и Git Bash.

```bash
bash build.sh build --release
bash build.sh test
```

Трейлер снимает сама программа: `bash build.sh build --release --features film`, затем `orbit --film <сцена> <файл.mp4>`. Сцены перечислены в [src/film.rs](src/film.rs), нужен `ffmpeg`.

## Чужие компоненты и товарные знаки

Список лицензий лежит в [THIRD_PARTY.md](THIRD_PARTY.md). Orbit Play — отдельная программа под [AGPL-3.0](remote/app/LICENSE).

Orbit не связан с Sony, Microsoft, Nintendo, Valve, Epic Games и Spotify и не одобрен ими. Их логотипов, звуков и шрифтов в проекте нет. Названия и обложки игр в трейлере принадлежат правообладателям.
