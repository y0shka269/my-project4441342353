using Microsoft.UI.Xaml.Controls;

namespace Haven.Client.Pages;

public sealed class NativeSectionPage : Page
{
    public NativeSectionPage(string title, string description)
    {
        Content = new StackPanel
        {
            Spacing = 12,
            Padding = new Microsoft.UI.Xaml.Thickness(28),
            Children =
            {
                new TextBlock { Text = title, FontSize = 28, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold },
                new TextBlock { Text = description, TextWrapping = Microsoft.UI.Xaml.TextWrapping.Wrap, Opacity = 0.75 }
            }
        };
    }
}
