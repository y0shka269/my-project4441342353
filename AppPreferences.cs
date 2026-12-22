using System.Text.Json;

namespace Haven.Client.Services;

internal sealed class AppPreferences
{
    private static readonly string FilePath = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "Haven", "client-settings.json");

    public string Theme { get; set; } = "System";
    public string Accent { get; set; } = "Coral";
    public string Language { get; set; } = "ru-RU";
    public int WindowWidth { get; set; } = 1280;
    public int WindowHeight { get; set; } = 820;
    public bool CompactSidebar { get; set; }
    public string StartPage { get; set; } = "overview";

    internal static AppPreferences Load()
    {
        try
        {
            if (File.Exists(FilePath))
                return JsonSerializer.Deserialize<AppPreferences>(File.ReadAllText(FilePath)) ?? new();
        }
        catch (Exception ex) { ClientDiagnostics.Write("Could not read client settings; defaults are used.", ex); }
        return new AppPreferences();
    }

    internal static void Save(AppPreferences value)
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(FilePath)!);
            File.WriteAllText(FilePath, JsonSerializer.Serialize(value, new JsonSerializerOptions { WriteIndented = true }));
        }
        catch (Exception ex) { ClientDiagnostics.Write("Could not save client settings.", ex); }
    }
}
