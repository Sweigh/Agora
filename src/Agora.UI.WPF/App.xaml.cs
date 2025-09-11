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
using Agora.Library.ViewModels.Config;
using Agora.Library.ViewModels.Main;
using Agora.UI.WPF.Services;
using Agora.UI.WPF.Util.Hook;
using Agora.UI.WPF.Views;

namespace Agora.UI.WPF;

/// <summary>
/// interaction logic for App.xaml
/// </summary>
/// <remarks>
/// MvvM : Agora use one view/template per WPF window.
/// </remarks>
public partial class App : Application, IDisposable
{ 
    private static string _logFilePath;
    private static Mutex _mutex = null;

    public static IServiceProvider ServiceProvider { get; private set; } // host not needed for now
    //public IConfiguration Configuration { get; private set; }

    // TODO Identify needed services that can be usefull to add : IConfiguration, ILoggerFactory, ...
    // https://marcominerva.wordpress.com/2019/03/06/using-net-core-3-0-dependency-injection-and-service-provider-with-wpf/
    // DI Setup - FULL STACK WPF (.NET CORE) MVVM
    // https://www.youtube.com/watch?v=3EzHn9ir5M8

    [STAThread]
    protected override void OnStartup(StartupEventArgs e)
    {
        // Optional: Force rendering mode if needed
        // RenderOptions.ProcessRenderMode = Global.DisableHardwareAcceleration ? RenderMode.SoftwareOnly : RenderMode.Default;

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
        
        // Enable WPF data binding error tracing
        EnableDataBindingTracing();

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
            "Local\\{{{0}}}{{{1}}}", guidAttr.Value, appName);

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

    // Here we pass all windows platform related implementations
    private static void ConfigureServices(IServiceCollection services, string args)
    {
        //services.Configure<AppSettings>(Configuration.GetSection(nameof(AppSettings)));

        services.AddSingleton<IWindowService, WindowService>()
            .AddSingleton<IProtocolRegisterService, ProtocolRegisterService>()
            .AddSingleton<IDialogService, DialogService>()
            .AddSingleton<INavigationService, NavigationService>()
            .AddSingleton<IAutoUpdaterService, AutoUpdaterService>()
            .AddSingleton<ISendInputService, SendInputService>()
            .AddSingleton<INotificationService, NotificationService>()
            .AddSingleton<IMessageAdapterService, MessageAdapterService>()
            .AddSingleton<IClipboardAdapterService, ClipboardAdapterService>()
            .AddSingleton<System.ComponentModel.TypeConverter, System.Windows.Forms.KeysConverter>()
            .AddSingleton<IHookService>(s => new SpongeWindow(s.GetRequiredService<WndProcService>().ProcessMessageAsync))
            // views
            .AddSingleton(s => new MainView(s.GetRequiredService<MainViewModel>()))
            .AddTransient(s => new ConfigView(s.CreateScope().ServiceProvider.GetRequiredService<ConfigViewModel>()))
            .AddTransient(s => new EditorView(s.GetRequiredService<EditorViewModel>()))
            .AddTransient(s => new RegexView(s.GetRequiredService<RegexManagerViewModel>()))
            .AddTransient<UpdateView>()
            // library
            .AddLibraryServices(args);
    }

    private void AppDispatcherUnhandledException(object sender, DispatcherUnhandledExceptionEventArgs e)
    {
        RunException(e.Exception);
        e.Handled = true;
    }
    
    private static void EnableDataBindingTracing()
    {
        // Enable WPF binding error tracing
        System.Diagnostics.PresentationTraceSources.DataBindingSource.Switch.Level = System.Diagnostics.SourceLevels.Error;
        System.Diagnostics.PresentationTraceSources.DataBindingSource.Listeners.Add(new BindingErrorTraceListener());
    }
    
    // Custom trace listener for binding errors
    private class BindingErrorTraceListener : System.Diagnostics.TraceListener
    {
        public override void Write(string message)
        {
            // Ignore partial messages
        }
        
        public override void WriteLine(string message)
        {
            try
            {
                var timestamp = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss.fff");
                var logMessage = $"[{timestamp}] BINDING ERROR: {message}\r\n";
                File.AppendAllText(_logFilePath, logMessage);
                System.Diagnostics.Debug.WriteLine($"BINDING ERROR: {message}");
            }
            catch { }
        }
    }

    private static void RunException(Exception ex)
    {
        try
        {
            var sb = new System.Text.StringBuilder();
            sb.AppendLine($"========== EXCEPTION LOGGED AT {DateTime.Now:yyyy-MM-dd HH:mm:ss.fff} ==========");
            sb.AppendLine($"Thread ID: {System.Threading.Thread.CurrentThread.ManagedThreadId}");
            sb.AppendLine($"Is Background Thread: {System.Threading.Thread.CurrentThread.IsBackground}");
            sb.AppendLine($"Exception Type: {ex.GetType().FullName}");
            sb.AppendLine($"Source: {ex.Source}");
            sb.AppendLine($"Message: {ex.Message}");
            
            // Add data context if available
            if (ex.Data != null && ex.Data.Count > 0)
            {
                sb.AppendLine("Exception Data:");
                foreach (var key in ex.Data.Keys)
                {
                    sb.AppendLine($"  {key}: {ex.Data[key]}");
                }
            }
            
            // Add target site information
            if (ex.TargetSite != null)
            {
                sb.AppendLine($"Target Site: {ex.TargetSite.DeclaringType?.FullName}.{ex.TargetSite.Name}");
            }
            
            sb.AppendLine($"Stack Trace:\r\n{ex.StackTrace}");
            
            // Log all inner exceptions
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
        
        // Only shutdown if there's no inner exception to process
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