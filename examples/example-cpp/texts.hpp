#pragma once

#include <map>
#include <string>

#include "generated/translations.hpp"

/// The generated texts of one language.
class Texts {
public:
    explicit Texts(const std::string& language);

    /// Returns the text of a message.
    std::string render(const translations::Message& message) const;

private:
    struct Text {
        bool is_template;
        std::string text;
    };
    std::map<std::string, Text> texts;
};
