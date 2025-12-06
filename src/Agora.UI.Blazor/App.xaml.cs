using Microsoft.Extensions.DependencyInjection;
using System;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows;
using System.Windows.Threading;
using Agora.Library.Services;
using Agora.Library.Services.Interface;
using Agora.Library.ViewModels;
using Agora.Library.ViewModels.Main;
using Agora.UI.Blazor.Services;
using Agora.UI.Blazor.Util.Hook;

namespace Agora.UI.Blazor;

/// <summary>
/// Blazor Hybrid WPF Application
/// </summary>
public partial class App : Application, IDisposable
{
    private static string _logFilePath;
    private static Mutex _mutex = null;

    public static IServiceProvider ServiceProvider { get; private set; }

    [STAThread]
    protected override void OnStartup(StartupEventArgs e)
    {
        // Set up early exception handlers FIRST - before anything else
        SetupEarlyExceptionHandlers();

        try
        {
            StartupCore(e);
        }
        catch (Exception ex)
        {
            LogStartupException(ex);
            Environment.Exit(1);
        }
    }

    private void SetupEarlyExceptionHandlers()
    {
        // Ensure log file path is set early
        var appData = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
        var agoraDir = Path.Combine(appData, "Agora");
        Directory.CreateDirectory(agoraDir);
        _logFilePath = Path.Combine(agoraDir, "agora_crash.log");

        // Catch unhandled exceptions from all threads
        AppDomain.CurrentDomain.UnhandledException += (sender, args) =>
        {
            var ex = args.ExceptionObject as Exception;
            LogStartupException(ex ?? new Exception($"Non-exception object thrown: {args.ExceptionObject}"));
        };

        // Catch unobserved task exceptions
        TaskScheduler.UnobservedTaskException += (sender, args) =>
        {
            LogStartupException(args.Exception);
            args.SetObserved();
        };
    }

    private static void LogStartupException(Exception ex)
    {
        try
        {
            var sb = new System.Text.StringBuilder();
            sb.AppendLine($"========== STARTUP EXCEPTION AT {DateTime.Now:yyyy-MM-dd HH:mm:ss.fff} ==========");
            sb.AppendLine($"Exception Type: {ex?.GetType().FullName ?? "null"}");
            sb.AppendLine($"Message: {ex?.Message ?? "null"}");
            sb.AppendLine($"Source: {ex?.Source ?? "null"}");
            sb.AppendLine($"Stack Trace:\r\n{ex?.StackTrace ?? "null"}");

            var innerEx = ex?.InnerException;
            int level = 1;
            while (innerEx != null)
            {
                sb.AppendLine($"\r\n--- Inner Exception {level} ---");
                sb.AppendLine($"Type: {innerEx.GetType().FullName}");
                sb.AppendLine($"Message: {innerEx.Message}");
                sb.AppendLine($"Stack Trace:\r\n{innerEx.StackTrace}");
                innerEx = innerEx.InnerException;
                level++;
            }

            sb.AppendLine("========== END STARTUP EXCEPTION ==========\r\n");

            if (!string.IsNullOrEmpty(_logFilePath))
            {
                File.AppendAllText(_logFilePath, sb.ToString());
            }
        }
        catch { }
    }

    private void StartupCore(StartupEventArgs e)
    {
        // Get the protocol URL passed as an argument, if any
        string urlArg = e.Args.Length > 0 ? e.Args[0] : null;

        // Initialize application services
        ServiceProvider = InitServices(urlArg);

        if (!TryInitMutex())
        {
            if (string.IsNullOrEmpty(urlArg))
            {
                // App is already running and no argument provided: just show info message
                ServiceProvider.GetRequiredService<IMessageAdapterService>().Show(
                    Library.Resources.Resources.Main188_Alreadystarted,
                    Library.Resources.Resources.Main189_Duplicateexecute,
                    Library.Models.Enums.MessageStatus.Information
                );
            }
            else
            {
                // App is already running and a protocol URL was passed: forward it to the running instance
                ServiceProvider.GetRequiredService<IProtocolHandlerService>().SendToRunningInstance(urlArg);
            }

            // Exit the current (secondary) instance
            Environment.Exit(0);
            return;
        }

        ResetLogFile();

        // Subscribe to global exception handler
        Current.DispatcherUnhandledException += AppDispatcherUnhandledException;

        // Initialize taskbar icon BEFORE AgoraService so startup notifications work
        var notificationService = ServiceProvider.GetRequiredService<INotificationService>();
        if (notificationService is BlazorNotificationService blazorNotification)
        {
            blazorNotification.Initialize();
        }

        // Starts Agora application.
        ServiceProvider.GetRequiredService<AgoraService>();

        base.OnStartup(e);
    }

    private static bool TryInitMutex()
    {
        // Create a unique mutex name based on the assembly
        var assembly = Assembly.GetExecutingAssembly();
        var appName = AppDomain.CurrentDomain.FriendlyName;
        var guidAttr = (GuidAttribute)Attribute.GetCustomAttribute(assembly, typeof(GuidAttribute));
        var mutexName = string.Format(CultureInfo.InvariantCulture,
            "Local\\{{{0}}}{{{1}}}", guidAttr?.Value ?? Guid.NewGuid().ToString(), appName);

        // Try to create a mutex to check if another instance is already running
        _mutex = new(true, mutexName, out bool createdNew);

        return createdNew;
    }

    private static void ResetLogFile()
    {
        _logFilePath = Path.GetFullPath("Agora.log");
        if (File.Exists(_logFilePath)) File.Delete(_logFilePath);
    }

    private static IServiceProvider InitServices(string args)
    {
        var sc = new ServiceCollection();
        ConfigureServices(sc, args);
        return sc.BuildServiceProvider();
    }

    private static void ConfigureServices(IServiceCollection services, string args)
    {
        // Add Blazor WebView services
        services.AddWpfBlazorWebView();
#if DEBUG
        services.AddBlazorWebViewDeveloperTools();
#endif

        // Platform-specific services (implementations will be added as we migrate)
        // Register BlazorNavigationService as both concrete type and interface (same instance)
        services.AddSingleton<ScreenPositionService>()
            .AddSingleton<ItemPopupService>()
            .AddSingleton<BlazorNavigationService>()
            .AddSingleton<INavigationService>(sp => sp.GetRequiredService<BlazorNavigationService>())
            .AddSingleton<IMessageAdapterService, BlazorMessageService>()
            .AddSingleton<INotificationService, BlazorNotificationService>()
            .AddSingleton<ISendInputService, SendInputService>()
            .AddSingleton<IClipboardAdapterService, ClipboardAdapterService>()
            .AddSingleton<IAutoUpdaterService, BlazorAutoUpdaterService>()
            .AddSingleton<IWindowService, BlazorWindowService>()
            .AddSingleton<IDialogService, BlazorDialogService>()
            .AddSingleton<IProtocolRegisterService, BlazorProtocolRegisterService>()
            .AddSingleton<System.ComponentModel.TypeConverter, System.Windows.Forms.KeysConverter>()
            .AddSingleton<IHookService>(s => new SpongeWindow(s.GetRequiredService<WndProcService>().ProcessMessageAsync))
            // Main window
            .AddSingleton<MainWindow>()
            // Editor window (transient - created on demand)
            .AddTransient<EditorWindow>()
            // Settings window (transient - created on demand)
            .AddTransient<SettingsWindow>()
            // Regex Manager window (transient - created on demand)
            .AddTransient<RegexWindow>()
            // Library services (cross-platform)
            .AddLibraryServices(args);
    }

    private void AppDispatcherUnhandledException(object sender, DispatcherUnhandledExceptionEventArgs e)
    {
        RunException(e.Exception);
        e.Handled = true;
    }

    private static void RunException(Exception ex)
    {
        try
        {
            var sb = new System.Text.StringBuilder();
            sb.AppendLine($"========== EXCEPTION LOGGED AT {DateTime.Now:yyyy-MM-dd HH:mm:ss.fff} ==========");
            sb.AppendLine($"Thread ID: {Thread.CurrentThread.ManagedThreadId}");
            sb.AppendLine($"Is Background Thread: {Thread.CurrentThread.IsBackground}");
            sb.AppendLine($"Exception Type: {ex.GetType().FullName}");
            sb.AppendLine($"Source: {ex.Source}");
            sb.AppendLine($"Message: {ex.Message}");

            if (ex.Data != null && ex.Data.Count > 0)
            {
                sb.AppendLine("Exception Data:");
                foreach (var key in ex.Data.Keys)
                {
                    sb.AppendLine($"  {key}: {ex.Data[key]}");
                }
            }

            if (ex.TargetSite != null)
            {
                sb.AppendLine($"Target Site: {ex.TargetSite.DeclaringType?.FullName}.{ex.TargetSite.Name}");
            }

            sb.AppendLine($"Stack Trace:\r\n{ex.StackTrace}");

            var innerEx = ex.InnerException;
            int innerLevel = 1;
            while (innerEx != null)
            {
                sb.AppendLine($"\r\n--- Inner Exception {innerLevel} ---");
                sb.AppendLine($"Type: {innerEx.GetType().FullName}");
                sb.AppendLine($"Message: {innerEx.Message}");
                sb.AppendLine($"Stack Trace:\r\n{innerEx.StackTrace}");
                innerEx = innerEx.InnerException;
                innerLevel++;
            }

            sb.AppendLine("========== END OF EXCEPTION ==========\r\n");

            File.AppendAllText(_logFilePath, sb.ToString());
        }
        catch { }

        if (ex.InnerException is null)
        {
            Current.Shutdown();
        }
    }

    protected override void OnExit(ExitEventArgs e)
    {
        if (ServiceProvider is IDisposable disposable)
        {
            disposable.Dispose();
        }
        Dispose();
        base.OnExit(e);
    }

    public void Dispose()
    {
        Dispose(true);
        GC.SuppressFinalize(this);
    }

    protected virtual void Dispose(bool disposing)
    {
        if (disposing && _mutex is not null)
        {
            _mutex.ReleaseMutex();
            _mutex.Close();
            _mutex = null;
        }
    }
}
