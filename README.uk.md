<div align="center">

<img src="assets/untab.svg" width="104" alt="Іконка Untab" />

# Untab

**Перетворює будь-який сайт на справжню програму для Windows.**

Власний .exe, іконка, ярлики й логіни.<br />
Закрив браузер з усіма вкладками, а програма лишилась.

[![Завантажити для Windows](https://img.shields.io/badge/Завантажити_для_Windows-B8560A?style=for-the-badge)](https://github.com/PhanLom/Untab/releases/latest/download/Untab-Setup.exe)

[![Release](https://img.shields.io/github/v/release/PhanLom/Untab?display_name=release&style=flat-square&label=release&color=B8560A)](https://github.com/PhanLom/Untab/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/PhanLom/Untab/build-and-release.yml?branch=main&style=flat-square&label=build)](https://github.com/PhanLom/Untab/actions/workflows/build-and-release.yml)
![Windows 10 і 11](https://img.shields.io/badge/Windows-10_%7C_11-0078D6?style=flat-square)
![Rust](https://img.shields.io/badge/Rust-WebView2-B7410E?style=flat-square&logo=rust&logoColor=white)
[![License: MIT](https://img.shields.io/badge/license-MIT-555?style=flat-square)](LICENSE)

[Можливості](#-можливості) · [Встановлення](#-встановлення) · [Під себе](#-під-себе) · [Як це працює](#-як-це-працює) · [Збірка](#-збірка) · [English](README.md)

</div>

<br />

<p align="center">
  <img src="docs/images/demo.gif" width="860" alt="Кнопки й назва треку з музичного сайту переїжджають у заголовок вікна й далі працюють" />
</p>

<p align="center"><sub>Клікаєш елемент на сторінці, і він переїжджає в заголовок. Кнопки працюють, текст оновлюється.</sub></p>

## ✨ Можливості

| | |
|---|---|
| 🪟 **Програма, а не вкладка** | Кожен застосунок має свій `.exe`, папку, кнопку на панелі задач, місце в «Пуску» та запис у «Встановлених програмах» |
| 🧩 **Заголовок під себе** | Закріплюй кнопки й текст із сайту, додавай «назад», «оновити» чи «поверх вікон», міняй порядок, бери колір сайту |
| 👥 **Кілька акаунтів** | Логіни в кожному застосунку окремі, тож один сайт можна відкрити під двома акаунтами |
| 🎧 **Трей і автозапуск** | Музика чи чат працюють далі, коли вікно закрите, або стартують разом із Windows |
| 🔌 **USB і COM-порти** | WebUSB, Web Serial і WebHID працюють, тож працюють і вебінструменти для заліза |
| 🛟 **Дбає про себе** | Знову відкриває застосунок, якщо впав рушій, і оновлюється одним кліком |
| 🎨 **Свій CSS і JavaScript** | Змінюй вигляд і поведінку будь-якого сайту |
| 🪶 **Легкий** | Інсталятор менший за 1 МБ. Рушій WebView2 у Windows уже є |

<table align="center">
  <tr>
    <td align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/manager-dark.png">
        <img src="docs/images/manager-light.png" width="410" alt="Вікно Untab із шістьма застосунками">
      </picture>
      <br /><sub><b>Усі застосунки в одному місці</b></sub>
    </td>
    <td align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.png">
        <img src="docs/images/settings-light.png" width="410" alt="Налаштування застосунку: адреса, назва, іконка, дія при закритті вікна">
      </picture>
      <br /><sub><b>У кожного свої налаштування</b></sub>
    </td>
  </tr>
</table>

<p align="center"><sub>Інтерфейс справжній, сайти на зображеннях вигадані.</sub></p>

## 📦 Встановлення

1. Завантаж і запусти [**Untab-Setup.exe**](https://github.com/PhanLom/Untab/releases/latest/download/Untab-Setup.exe). Він запитає мову, ярлики й папку. Права адміністратора не потрібні.
2. Натисни **Додати застосунок** і введи адресу. Назву й іконку Untab знайде сам.
3. Натисни **Створити**. Застосунок відкриється і з'явиться в «Пуску».

Не хочеш встановлювати? [untab.exe](https://github.com/PhanLom/Untab/releases/latest/download/untab.exe) працює сам по собі.

> [!NOTE]
> Файли ще не підписані, тому Windows може попередити про невідомого видавця.

Видалити застосунок можна з його меню в Untab або через «Встановлені програми» Windows. Разом із ним зникнуть його логіни й дані.

## 🎛 Під себе

| Що | Як |
|---|---|
| **Заголовок** | Натисни олівець у вікні застосунку, клікай елементи сторінки, перетягуй їх у потрібному порядку |
| **Один сайт** | *Відкрити папку* в меню застосунку, далі правиш `custom.css` і `custom.js` |
| **Сам Untab** | *Параметри > Файли інтерфейсу > Редагувати* відкриває HTML, CSS і JavaScript усіх вікон. Перезбирати не треба, просто відкрий вікно знову |
| **Мова** | Українська та англійська вже є. Для іншої вибери *Параметри > Додати мову*, скопіюй `en.json`, наприклад, у `pl.json` і переклади |

## 🧭 Як це працює

```mermaid
flowchart LR
    M["Untab<br/>менеджер"] -->|створює| A["Музика.exe"]
    M -->|створює| B["Пошта.exe"]
    M -->|створює| C["Роутер.exe"]

    subgraph S["Спільний рушій"]
        A
        B
    end
    subgraph O["Власний рушій"]
        C
    end

    S --- P1[("Логіни музики")]
    S --- P2[("Логіни пошти")]
    O --- P3[("Логіни роутера")]
```

- **Жодного зв'язку з браузером.** Застосунок – окрема програма з окремим процесом рушія. Що б ти не робив у Chrome чи Edge, на нього це не впливає.
- **Один файл програми.** `Музика.exe` і `Пошта.exe` – точні копії `untab.exe`, які впізнають свій застосунок за папкою. Іконку дають ярлик і вікно.
- **Два види ізоляції.** Застосунки можуть ділити один рушій, щоб економити пам'ять, або мати власний. Логіни окремі в обох випадках.
- **Справжні кліки.** Кнопка в заголовку для сайту – це клік на самій сторінці. Тому вона може відкрити вибір пристрою, який сайти дозволяють лише після кліку.
- **Оновлення.** Коли відкриваєш Untab, він перевіряє нові релізи на GitHub, а завантажений файл звіряє перед встановленням. Це можна вимкнути в *Параметрах*.
- **Пам'ять.** Сам Untab легкий, але сайту потрібно стільки ж пам'яті, скільки й у браузері.

<details>
<summary><b>Де що лежить</b></summary>

```text
%LOCALAPPDATA%\Untab
├─ apps\<id>          папка кожного застосунку
│  ├─ <Назва>.exe
│  ├─ app.json        налаштування й заголовок
│  ├─ custom.css      твої зміни сайту
│  ├─ custom.js
│  └─ profile         логіни, якщо рушій власний
├─ shared             логіни застосунків зі спільним рушієм
├─ ui                 твоя копія інтерфейсу, якщо правиш його
├─ locales            твої переклади
└─ untab.log          помилки й назви сайтів, без повних адрес
```

</details>

> [!TIP]
> Деякі сервіси можуть не пускати в акаунт із вбудованого браузера. Untab не намагається це обійти.

## 🛠 Збірка

Потрібні Rust 1.92 або новіший і Visual Studio C++ Build Tools.

```powershell
cargo build --release
cargo test
```

Повна перевірка, інсталятор, карта коду та порядок релізів описані в [англійській версії](README.md#-build).

## 🤝 Участь

Помилки, ідеї та переклади чекаю в [Issues](https://github.com/PhanLom/Untab/issues).

## 📄 Ліцензія

[MIT](LICENSE) · Натхненний програмою Spider для GNOME
