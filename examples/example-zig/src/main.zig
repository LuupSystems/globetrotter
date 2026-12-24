const std = @import("std");
const texts = @import("texts.zig");
const translations = @import("generated/translations.zig");

pub fn main() !void {
    var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
    defer arena.deinit();
    const greeting = translations.inboxGreeting(.{ .count = 3, .name = "Ada" });
    std.debug.print("{s}\n", .{try texts.render(arena.allocator(), .en, greeting)});
}
