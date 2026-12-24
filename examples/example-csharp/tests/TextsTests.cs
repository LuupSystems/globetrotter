using Example.Generated;

namespace Example.Tests;

[TestClass]
public sealed class TextsTests
{
    [TestMethod]
    [DataRow("en", "Inbox", "Hello Zoë & Co, you have 3 new messages.")]
    [DataRow("de", "Posteingang", "Hallo Zoë & Co, du hast 3 neue Nachrichten.")]
    [DataRow("fr", "Boîte de réception", "Bonjour Zoë & Co, vous avez 3 nouveaux messages.")]
    public void RendersEveryLanguage(string language, string title, string greeting)
    {
        var texts = new Texts(language);
        Assert.AreEqual(title, texts.Render(Translations.InboxTitle()));
        Assert.AreEqual(greeting, texts.Render(Translations.InboxGreeting(count: 3, name: "Zoë & Co")));
    }

    /// <summary>The compiler rejects any other arguments.</summary>
    [TestMethod]
    public void DeclaresTheArgumentTypes()
    {
        var parameters = typeof(Translations).GetMethod("InboxGreeting")!.GetParameters();
        CollectionAssert.AreEqual(
            new[] { typeof(long), typeof(string) },
            parameters.Select(parameter => parameter.ParameterType).ToArray());
    }
}
