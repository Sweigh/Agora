using System;
using System.IO;
using System.Text;

namespace Xiletrade.Library.Services;

/// <summary>
/// Simple file-based debug logger for troubleshooting
/// </summary>
public static class DebugLogger
{
    private static readonly object _lock = new object();
    private static readonly string _logPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
    private const int MaxLogSize = 10 * 1024 * 1024; // 10MB

    static DebugLogger()
    {
        try
        {
            // Rotate log if too large
            if (File.Exists(_logPath))
            {
                var fileInfo = new FileInfo(_logPath);
                if (fileInfo.Length > MaxLogSize)
                {
                    var backupPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, $"debug.{DateTime.Now:yyyyMMdd_HHmmss}.log");
                    File.Move(_logPath, backupPath);
                }
            }

            // Write startup header
            WriteLine("=================================");
            WriteLine($"Xiletrade Debug Log Started: {DateTime.Now:yyyy-MM-dd HH:mm:ss}");
            WriteLine("=================================");
        }
        catch
        {
            // Silently fail if we can't create log
        }
    }

    public static void WriteLine(string message)
    {
        try
        {
            lock (_lock)
            {
                var timestamp = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss.fff");
                var logLine = $"[{timestamp}] {message}{Environment.NewLine}";
                File.AppendAllText(_logPath, logLine, Encoding.UTF8);
            }
        }
        catch
        {
            // Silently fail if we can't write to log
        }
    }

    public static void WriteException(string context, Exception ex)
    {
        try
        {
            var sb = new StringBuilder();
            sb.AppendLine($"[ERROR] {context}");
            sb.AppendLine($"  Message: {ex.Message}");
            sb.AppendLine($"  Type: {ex.GetType().Name}");
            if (!string.IsNullOrEmpty(ex.StackTrace))
            {
                sb.AppendLine("  Stack Trace:");
                foreach (var line in ex.StackTrace.Split('\n'))
                {
                    sb.AppendLine($"    {line.Trim()}");
                }
            }
            if (ex.InnerException != null)
            {
                sb.AppendLine($"  Inner Exception: {ex.InnerException.Message}");
            }
            
            WriteLine(sb.ToString());
        }
        catch
        {
            // Silently fail
        }
    }

    public static void Clear()
    {
        try
        {
            lock (_lock)
            {
                if (File.Exists(_logPath))
                {
                    File.Delete(_logPath);
                }
            }
        }
        catch
        {
            // Silently fail
        }
    }
}