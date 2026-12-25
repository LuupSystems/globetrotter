#include "texts.hpp"

#include <fstream>
#include <inja/inja.hpp>

Texts::Texts(const std::string& language) {
    std::ifstream file("generated/" + language + ".json");
    const auto json = nlohmann::json::parse(file);
    for (const auto& [key, text] : json.at("translations").items()) {
        const bool is_template = text.contains("template");
        texts[key] = {is_template, text.at(is_template ? "template" : "literal")};
    }
}

std::string Texts::render(const translations::Message& message) const {
    const auto& text = texts.at(message.key);
    if (!text.is_template) {
        return text.text;
    }
    nlohmann::json arguments;
    for (const auto& [name, argument] : message.arguments) {
        std::visit(
            [&](const auto& value) {
                if constexpr (std::is_same_v<decltype(value), const std::any&>) {
                    // For this renderer, an `any` argument has to be a JSON value,
                    // as in `nlohmann::json{1, 2}`.
                    arguments[name] = std::any_cast<nlohmann::json>(value);
                } else {
                    arguments[name] = value;
                }
            },
            argument);
    }
    return inja::render(text.text, arguments);
}
