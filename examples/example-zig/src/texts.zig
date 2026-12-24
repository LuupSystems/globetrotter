const std = @import("std");
const translations = @import("generated/translations.zig");

pub const Language = enum { en, de, fr };

const Text = struct { literal: ?[]const u8 = null, template: ?[]const u8 = null };
const File = struct { translations: std.json.ArrayHashMap(Text) };

/// Returns the text of a message in a language.
pub fn render(gpa: std.mem.Allocator, language: Language, message: anytype) ![]const u8 {
    const json = switch (language) {
        inline else => |tag| @embedFile("generated/" ++ @tagName(tag) ++ ".json"),
    };
    const file = try std.json.parseFromSliceLeaky(File, gpa, json, .{ .ignore_unknown_fields = true });
    const text = file.translations.map.get(message.key).?;

    // The templates only use `{{name}}`, which needs no template engine.
    var rendered = text.template orelse return text.literal.?;
    inline for (@typeInfo(@TypeOf(message.arguments)).@"struct".field_names) |name| {
        const value = @field(message.arguments, name);
        const format = if (@TypeOf(value) == []const u8) "{s}" else "{}";
        const printed = try std.fmt.allocPrint(gpa, format, .{value});
        rendered = try std.mem.replaceOwned(u8, gpa, rendered, "{{" ++ name ++ "}}", printed);
    }
    return rendered;
}

test "renders every language" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    for ([_]struct { Language, []const u8, []const u8 }{
        .{ .en, "Inbox", "Hello Zoë & Co, you have 3 new messages." },
        .{ .de, "Posteingang", "Hallo Zoë & Co, du hast 3 neue Nachrichten." },
        .{ .fr, "Boîte de réception", "Bonjour Zoë & Co, vous avez 3 nouveaux messages." },
    }) |expected| {
        const language, const title, const greeting = expected;
        try std.testing.expectEqualStrings(
            title,
            try render(arena.allocator(), language, translations.inboxTitle()),
        );
        const message = translations.inboxGreeting(.{ .count = 3, .name = "Zoë & Co" });
        try std.testing.expectEqualStrings(greeting, try render(arena.allocator(), language, message));
    }
}

test "declares the argument types" {
    const Arguments = @TypeOf(translations.inboxGreeting(.{ .count = 3, .name = "Ada" }).arguments);
    try std.testing.expect(@FieldType(Arguments, "count") == i64);
    try std.testing.expect(@FieldType(Arguments, "name") == []const u8);
}
