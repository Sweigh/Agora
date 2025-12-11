<h1 align="center"><img src="https://i.imgur.com/dhWQgtY.png" width="30" height="30" alt="Agora logo"> Agora</h1>
<h3 align="center">POE Overlay, Price Checker and Helper tool for Path Of Exile series.  </h3>

<p align="center">
<a href="https://maxensas.github.io/Agora/">
<img src="https://github.com/user-attachments/assets/7e2ad410-7508-4348-b968-cc0dbbf5b10e" alt="Open official website"/></a>
<a href="https://github.com/maxensas/Agora/releases/latest/download/Agora_win-x64.7z">
<img src="https://github.com/user-attachments/assets/c3664da6-b66b-49ef-b3c9-992ae7749dd7" alt="Download latest version"/></a>
<br/>
<br/>
<a href="https://github.com/maxensas/Agora/releases/">
<img alt="Release" src="https://img.shields.io/github/release/maxensas/Agora.svg"/></a>
<a href="https://github.com/maxensas/Agora/activity">
<img alt="Commits since latest release" src="https://img.shields.io/github/commits-since/maxensas/Agora/latest/dev"/></a>
<a href="https://discord.gg/AXP5VntYgA">
<img alt="Discord" src="https://img.shields.io/static/v1?label=Join&message=Discord&color=7289da&logo=discord"/></a>
<a href="https://github.com/maxensas/Agora/releases/">
<img alt="Github all releases" src="https://img.shields.io/github/downloads/maxensas/Agora/total.svg"/></a>
<a href="https://GitHub.com/maxensas/Agora/releases/">
<img alt="Github latest release" src="https://img.shields.io/github/downloads/maxensas/Agora/latest/total.svg"/></a>
</p> 

https://github.com/user-attachments/assets/860692db-38f8-4a7e-ad52-31c8631e67cb  

---
# Everyone can contribute
## Star :star:
The easiest way to show your **support** is by **starring** the repository.

## Reporting Bugs :bug:
Here is a **simple guide** to follow : [Reporting guideline](https://github.com/maxensas/Agora/issues/48)   
Please check if the **issue** has already been reported. If so, feel free to provide additional information.

## Developer area :alien:

This is a **standalone desktop application** developed using latest Microsoft **.NET** SDK.

If you want to share your ideas, you can contribute as a developer by following our [contributing guide](https://github.com/maxensas/Agora/blob/master/CONTRIBUTING.md).

### Development Versions

Agora has two implementations:

| Version | Stack | Status | Directory |
|---------|-------|--------|-----------|
| **Blazor** | C# + WPF + Blazor WebView2 | Production | `src/` |
| **Tauri** | Rust + SolidJS + Tauri v2 | In Development | `tauri/` |

#### Building Tauri Version
```bash
cd tauri
npm install
npm run tauri build
```

See [tauri/README.md](tauri/README.md) for more details.
 
| Project | License |
|---------|---------|
| [WPF UI](https://github.com/maxensas/Agora/tree/master/src/Agora.UI.WPF) | [GPLv3](https://github.com/maxensas/Agora/blob/master/licenses/LICENSE_Agora) |
| [Library](https://github.com/maxensas/Agora/tree/master/src/Agora.Library) | [LGPLv3](https://github.com/maxensas/Agora/blob/master/licenses/LICENSE_AgoraLibrary) |
| [Json generator](https://github.com/maxensas/Agora/tree/master/src/Agora.Json) | [MIT](https://github.com/maxensas/Agora/blob/master/licenses/LICENSE_AgoraJson) |

Agora isn't affiliated with or endorsed by Grinding Gear Games in any way.<br>