using System.Diagnostics;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;

namespace Haven.Client.Services;

internal static class ClientDiagnostics
{
    private static readonly string LogDirectory = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "Haven", "logs");
    private static readonly object Sync = new();

    internal static string LogPath => Path.Combine(LogDirectory, "haven-client.log");

    internal static void Write(string message, Exception? exception = null)
    {
        try
        {
            Directory.CreateDirectory(LogDirectory);
            var entry = new StringBuilder()
                .Append('[').Append(DateTimeOffset.Now.ToString("O")).Append("] ")
                .AppendLine(message);

            if (exception is not null)
            {
                entry.AppendLine("Exception.ToString():");
                entry.AppendLine(exception.ToString());
                for (var current = exception; current is not null; current = current.InnerException)
                {
                    entry.AppendLine($"Exception details: {current.GetType().FullName}");
                    entry.AppendLine($"HRESULT: 0x{current.HResult:X8}");
                    if (!string.IsNullOrWhiteSpace(current.Source)) entry.AppendLine($"Source: {current.Source}");
                    if (current.TargetSite is not null) entry.AppendLine($"Target: {current.TargetSite}");
                    AppendOptionalProperty(entry, current, "LineNumber");
                    AppendOptionalProperty(entry, current, "LinePosition");
                    AppendOptionalProperty(entry, current, "ErrorCode");
                    if (current.Data.Count > 0)
                    {
                        entry.AppendLine("Exception.Data:");
                        foreach (System.Collections.DictionaryEntry item in current.Data)
                            entry.AppendLine($"  {item.Key ?? "<null>"}: {item.Value ?? "<null>"}");
                    }
                }
            }

            entry.AppendLine();
            lock (Sync)
                File.AppendAllText(LogPath, entry.ToString(), new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
        }
        catch
        {
            // Diagnostics must never prevent the UI from starting.
        }
    }

    internal static void WriteRuntimeContext()
    {
        try
        {
            var assembly = Assembly.GetEntryAssembly();
            var processPath = Environment.ProcessPath ?? Process.GetCurrentProcess().MainModule?.FileName ?? "unknown";
            Write(
                "Startup environment: " +
                $"AppVersion={assembly?.GetName().Version?.ToString() ?? "unknown"}; " +
                $"OS={Environment.OSVersion}; OSArchitecture={RuntimeInformation.OSArchitecture}; " +
                $"ProcessArchitecture={RuntimeInformation.ProcessArchitecture}; " +
                $"Runtime={RuntimeInformation.FrameworkDescription}; " +
                $"ProcessPath={processPath}; BaseDirectory={AppContext.BaseDirectory}");
        }
        catch
        {
            // Environment context is best-effort only.
        }
    }

    private static void AppendOptionalProperty(StringBuilder target, Exception exception, string propertyName)
    {
        try
        {
            var property = exception.GetType().GetProperty(propertyName, BindingFlags.Instance | BindingFlags.Public);
            var value = property?.GetValue(exception);
            if (value is not null) target.AppendLine($"{propertyName}: {value}");
        }
        catch
        {
            // Some XAML exception properties may not be readable on every Windows App SDK version.
        }
    }

    internal static void ShowStartupFailure(Exception exception)
    {
        var message = "Haven could not start. Details were saved to:" + Environment.NewLine + LogPath +
                      Environment.NewLine + Environment.NewLine +
                      exception.GetType().Name + ": " + exception.Message;
        MessageBox(IntPtr.Zero, message, "Haven — startup error", 0x10);
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern int MessageBox(IntPtr hWnd, string text, string caption, uint type);
}
