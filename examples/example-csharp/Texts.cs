using System.Text.Json;
using HandlebarsDotNet;
using static Example.Generated.Translations;

namespace Example;

/// <summary>The generated texts of one language.</summary>
public sealed class Texts(string language)
{
    // The texts are not HTML, so values are inserted as they are.
    private readonly IHandlebars handlebars = Handlebars.Create(new() { NoEscape = true });

    private readonly JsonElement texts = JsonDocument
        .Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Generated", $"{language}.json")))
        .RootElement.GetProperty("translations");

    /// <summary>Returns the text of a message.</summary>
    public string Render(Message message)
    {
        var text = texts.GetProperty(message.Key);
        return text.TryGetProperty("literal", out var literal)
            ? literal.GetString()!
            : handlebars.Compile(text.GetProperty("template").GetString()!)(message.Arguments);
    }
}
