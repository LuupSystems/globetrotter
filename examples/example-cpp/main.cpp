#include <iostream>

#include "texts.hpp"

int main() {
    std::cout << Texts("en").render(translations::inbox_greeting(3, "Ada")) << '\n';
}
