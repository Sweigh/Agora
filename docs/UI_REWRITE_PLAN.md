# Agora UI Rewrite Plan: Blazor Hybrid with WPF Host

**Date:** December 2024
**Status:** Approved for Implementation
**Timeline:** 8-12 weeks
**Risk:** Medium (mitigated by incremental migration)

---

## Executive Summary

Rewrite the Agora UI from pure WPF to **Blazor Hybrid with WPF host**, replacing 60+ XAML files with modern Razor components and CSS. This approach:
- Preserves 100% of existing business logic (Agora.Library)
- Keeps all native capabilities (hotkeys, input simulation, clipboard)
- Provides modern, responsive UI with CSS Grid/Flexbox
- Is industry-validated by Sidekick (another major PoE tool)

---

## Industry Research: Overlay Technology Landscape

### Category 1: True In-Game Overlays (DirectX Injection)

These inject into the game process and draw directly on the framebuffer.

| Tool | Technology | Notes |
|------|------------|-------|
| Steam Overlay | C++ + DirectX/Vulkan hooks | DLL injection, hooks Present() |
| Discord Overlay | C++ native + Electron | Native module for graphics hooks |
| NVIDIA GeForce | C++ + NVFBC | Hardware-level GPU capture |
| MSI Afterburner/RTSS | C++ + DirectX hooks | Shared memory for data |
| [GoVerlay](https://github.com/hiitiger/goverlay) | C++ hooks + Any UI | Library for Electron/WPF/Qt in-game |

**Why NOT for Agora:**
- Requires C++ native code and DirectX expertise
- DLL signing required (many games block unsigned DLLs)
- Anti-cheat compatibility issues
- Overkill complexity for a companion window app

### Category 2: Windowed Overlays / Companion Apps (What Agora Is)

These are separate windows that appear on top of games (windowed/borderless mode).

| Tool | Framework | UI Technology | Source |
|------|-----------|---------------|--------|
| **Sidekick** | C# .NET + WPF + WebView2 | **Blazor** | [GitHub](https://github.com/Sidekick-Poe/Sidekick) |
| **Awakened PoE Trade** | Electron | Vue + TypeScript | [GitHub](https://github.com/SnosMe/awakened-poe-trade) |
| **PoE Overlay** | Electron | Angular + TypeScript | [GitHub](https://github.com/PoE-Overlay-Community/PoE-Overlay-Community-Fork) |
| **Exilence Next** | Electron + .NET Core | React + TypeScript | [GitHub](https://github.com/viktorgullmark/exilence-next) |

**Key Finding: 100% of successful PoE tools use web-based UIs**

### Sidekick Case Study (Validates Our Approach)

Sidekick's documented evolution mirrors our situation exactly:

1. **Started with WPF** (like Agora)
2. **Experienced memory/performance issues** with WPF
   - Quote from devs: "WPF technology being very picky with its data"
3. **Migrated to Blazor + WebView2** (our recommended architecture)
4. **Uses SharpHook** for global hotkeys
5. **Current architecture:** *"web application running inside a WebView2 provided by WPF"*

---

## Technology Comparison

### Why Blazor Hybrid over Electron?

| Factor | Electron | Blazor Hybrid |
|--------|----------|---------------|
| **Memory Usage** | ~150-200MB (Chromium + Node.js) | ~80-120MB (WebView2 shared) |
| **Binary Size** | ~150MB+ | ~50-80MB |
| **.NET Interop** | IPC/subprocess required | Direct method calls |
| **Existing Code** | Must rewrite to JavaScript | 100% reusable |
| **Developer Expertise** | JavaScript/TypeScript | C# (existing knowledge) |
| **Runtime** | Bundled Chromium | WebView2 (system component) |

### Why Blazor Hybrid over Pure WPF?

| Factor | WPF (Current) | Blazor Hybrid |
|--------|---------------|---------------|
| **Layout System** | Complex Measure/Arrange | CSS Flexbox/Grid (GPU-accelerated) |
| **Styling** | DataTriggers (15+ per element) | CSS classes (browser-optimized) |
| **Hot Reload** | Limited | Full hot reload support |
| **Debugging** | VS debugger | Browser DevTools + VS |
| **Performance** | Memory issues (per Sidekick) | Proven improvement |
| **AI Assistance** | XAML has limited tooling | HTML/CSS has excellent AI support |

### Why NOT DirectX Injection?

- Agora is a **companion window**, not an in-game overlay
- DirectX injection requires C++, DLL signing, anti-cheat compatibility
- ALL successful PoE tools use windowed overlays, not injection
- Unnecessary complexity for this use case

---

## Architecture

```
┌─────────────────────────────────────────────────────────────┐
│  WPF Shell (minimal)                                        │
│  - MainWindow.xaml with BlazorWebView control               │
│  - System tray icon (Hardcodet.NotifyIcon.Wpf)              │
│  - Native window management (drag, resize, minimize)        │
├─────────────────────────────────────────────────────────────┤
│  Blazor Components (Razor/HTML/CSS)                         │
│  - All UI rendering via WebView2                            │
│  - Direct .NET interop (no serialization/IPC)               │
│  - Hot reload during development                            │
├─────────────────────────────────────────────────────────────┤
│  Agora.Library (UNCHANGED)                                  │
│  - All ViewModels (MainViewModel, FormViewModel, etc.)      │
│  - All Services (PoeApiService, RateLimiterService, etc.)   │
│  - All Models and data structures                           │
├─────────────────────────────────────────────────────────────┤
│  Native Services (copied from WPF project)                  │
│  - SpongeWindow.cs (global hotkey hooks)                    │
│  - SendInputService.cs (keyboard/mouse simulation)          │
│  - ClipboardAdapterService.cs (clipboard operations)        │
│  - Native.cs (P/Invoke definitions)                         │
└─────────────────────────────────────────────────────────────┘
```

---

## Project Structure

```
src/Agora.UI.Blazor/
├── Agora.UI.Blazor.csproj              # Project file
├── App.xaml / App.xaml.cs              # WPF entry, DI configuration
├── MainWindow.xaml / MainWindow.xaml.cs # Minimal WPF shell
│
├── wwwroot/                            # Static web assets
│   ├── index.html                      # Blazor entry point
│   ├── css/
│   │   ├── app.css                     # Main application styles
│   │   └── poe-theme.css               # PoE color palette & variables
│   └── fonts/                          # Icon fonts
│
├── Components/
│   ├── App.razor                       # Root Blazor component
│   ├── _Imports.razor                  # Global Razor imports
│   │
│   ├── Layout/
│   │   ├── MainLayout.razor            # Page layout wrapper
│   │   └── WindowChrome.razor          # Custom title bar
│   │
│   ├── Main/                           # Primary UI components
│   │   ├── MainView.razor              # Main container
│   │   ├── Header.razor                # Item name, league selector
│   │   ├── QuickPanel.razor            # Trade results list
│   │   ├── TradeResultRow.razor        # Individual result row
│   │   ├── ModList.razor               # Mod filter checkboxes
│   │   ├── ItemPanel.razor             # Item display/tooltip
│   │   └── RateLimitBar.razor          # API status indicator
│   │
│   ├── Config/                         # Settings components
│   │   ├── ConfigView.razor            # Settings page
│   │   └── ShortcutEditor.razor        # Hotkey configuration
│   │
│   └── Shared/                         # Reusable components
│       ├── MinMaxInput.razor           # Numeric range input
│       ├── PriceDisplay.razor          # Currency display
│       └── LoadingSpinner.razor        # Loading indicator
│
├── Services/                           # Blazor-specific services
│   ├── BlazorNavigationService.cs      # INavigationService impl
│   ├── BlazorMessageService.cs         # IMessageAdapterService impl
│   └── BlazorNotificationService.cs    # INotificationService impl
│
└── Util/                               # Native services (copied)
    ├── Hook/
    │   ├── SpongeWindow.cs             # Global hotkey hooks
    │   └── Mouse.cs                    # Mouse hooks
    ├── Interop/
    │   └── Native.cs                   # P/Invoke definitions
    └── Services/
        ├── SendInputService.cs         # Keyboard/mouse simulation
        └── ClipboardAdapterService.cs  # Clipboard operations
```

---

## Implementation Phases

### Phase 1: Project Setup (Week 1)

**Deliverables:**
- [ ] Create `Agora.UI.Blazor.csproj` with BlazorWebView
- [ ] Set up DI container mirroring WPF structure
- [ ] Copy native service files (SpongeWindow, SendInput, etc.)
- [ ] Create `wwwroot/` structure with base HTML
- [ ] Implement `poe-theme.css` with PoE color palette

**Key Files:**
```xml
<!-- Agora.UI.Blazor.csproj -->
<Project Sdk="Microsoft.NET.Sdk.Razor">
  <PropertyGroup>
    <TargetFramework>net9.0-windows</TargetFramework>
    <OutputType>WinExe</OutputType>
    <UseWPF>true</UseWPF>
  </PropertyGroup>

  <ItemGroup>
    <PackageReference Include="Microsoft.AspNetCore.Components.WebView.Wpf" Version="9.0.0" />
    <PackageReference Include="Hardcodet.NotifyIcon.Wpf" Version="2.0.1" />
  </ItemGroup>

  <ItemGroup>
    <ProjectReference Include="..\Agora.Library\Agora.Library.csproj" />
  </ItemGroup>
</Project>
```

### Phase 2: Core Components (Weeks 2-4)

**Priority Order (based on pain points):**

1. **QuickPanel.razor** - Trade results list (HIGHEST PRIORITY)
   - CSS Grid layout for reliable responsiveness
   - Virtualization for large result sets

2. **TradeResultRow.razor** - Individual result display
   - Rarity coloring via CSS classes
   - Click handlers for whisper/details

3. **WindowChrome.razor** - Custom title bar
   - Drag-to-move support
   - Minimize/close buttons

4. **Header.razor** - Item name and controls
5. **ModList.razor** - Filter checkboxes
6. **ItemPanel.razor** - Item details display

### Phase 3: Navigation & Window Management (Week 5)

**Deliverables:**
- [ ] Implement `BlazorNavigationService`
- [ ] Window show/hide on hotkey
- [ ] Drag-to-move functionality
- [ ] Multi-window support (Config, Editor views)

### Phase 4: Secondary Views (Weeks 6-7)

**Views to Implement:**
- [ ] ConfigView.razor - Settings page
- [ ] EditorView.razor - Filter editor
- [ ] RegexView.razor - Pattern management
- [ ] ShortcutEditor.razor - Hotkey configuration

### Phase 5: Polish & Optimization (Weeks 8-10)

**Performance:**
- [ ] Virtualization using `<Virtualize>` component
- [ ] Debounce rapid property updates
- [ ] Optimize re-renders with `@key` directives

**Testing:**
- [ ] Rapid hotkey press testing (no deadlocks)
- [ ] Memory usage monitoring
- [ ] Response time validation (<100ms hotkey-to-popup)

---

## Critical Files Reference

### Keep Unchanged (From Agora.Library)
All files in `src/Agora.Library/` work unchanged:
- ViewModels: `MainViewModel`, `FormViewModel`, `ResultViewModel`, etc.
- Services: `PoeApiService`, `RateLimiterService`, `DataManagerService`, etc.
- Models: All serializable models and data structures

### Copy From WPF Project (Native Services)
These files need to be copied (not modified):
- `src/Agora.UI.WPF/Util/Hook/SpongeWindow.cs`
- `src/Agora.UI.WPF/Util/Hook/Mouse.cs`
- `src/Agora.UI.WPF/Shared/Interop/Native.cs`
- `src/Agora.UI.WPF/Services/SendInputService.cs`
- `src/Agora.UI.WPF/Services/ClipboardAdapterService.cs`

### New Implementations Required
- `BlazorNavigationService.cs` - Implement `INavigationService`
- `BlazorMessageService.cs` - Implement `IMessageAdapterService`
- `BlazorNotificationService.cs` - Implement `INotificationService`

### XAML → Razor Migration Map

| WPF File | Blazor File | Complexity | Priority |
|----------|-------------|------------|----------|
| MainView.xaml | MainView.razor | Medium | 1 |
| Quick.xaml | QuickPanel.razor | **High** | 1 |
| TradeResultRow.xaml | TradeResultRow.razor | Medium | 1 |
| Header.xaml | Header.razor | Low | 2 |
| ModList.xaml | ModList.razor | Medium | 2 |
| ItemControlPanel.xaml | ItemPanel.razor | Medium | 2 |
| ConfigView.xaml | ConfigView.razor | High | 3 |
| EditorView.xaml | EditorView.razor | High | 3 |

---

## Success Criteria

| Metric | Target | Current Baseline |
|--------|--------|------------------|
| **Hotkey-to-popup latency** | <100ms | ~50ms |
| **Scroll performance** | 60fps with 100+ results | Stuttering reported |
| **Rapid hotkey presses** | No freezing/deadlock | Previous deadlock issues |
| **Memory (idle)** | Stable | Growing over time |
| **Hot reload** | <2 seconds | N/A (new capability) |

---

## Rollback Strategy

The WPF UI (`Agora.UI.WPF`) remains functional throughout development:

1. **Parallel Development**: Both UIs can coexist in the solution
2. **Incremental Testing**: Each component tested before moving on
3. **WPF Hotfixes**: Can release WPF updates while Blazor matures
4. **Feature Parity Gate**: Switch only when Blazor UI matches WPF features

---

## References

### External Resources
- [Sidekick GitHub](https://github.com/Sidekick-Poe/Sidekick) - Reference implementation
- [Awakened PoE Trade](https://github.com/SnosMe/awakened-poe-trade) - Popular Electron alternative
- [BlazorWebView Documentation](https://learn.microsoft.com/en-us/aspnet/core/blazor/hybrid/) - Microsoft docs
- [GoVerlay](https://github.com/hiitiger/goverlay) - DirectX overlay library
- [In-Game Overlays: How They Work](https://fredemmott.com/blog/2022/05/31/in-game-overlays.html)

### Internal Files
- Current WPF implementation: `src/Agora.UI.WPF/`
- Business logic: `src/Agora.Library/`
- Known issues: `CLAUDE.md` (deadlock fixes, threading patterns)
