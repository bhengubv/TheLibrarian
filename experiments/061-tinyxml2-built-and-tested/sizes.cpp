// DO THE TWO COMPILERS AGREE ON EVERY LAYOUT?
//
// g++ compiles the program that USES the library, so every size and offset
// has to match or the two halves write over each other's memory. This prints
// them, and the same program is compiled by both compilers and the output
// compared.
#include "tinyxml2.h"
#include <cstdio>
#include <cstddef>

using namespace tinyxml2;

int main()
{
    std::printf("StrPair %d\n", (int)sizeof(StrPair));
    std::printf("XMLNode %d\n", (int)sizeof(XMLNode));
    std::printf("XMLText %d\n", (int)sizeof(XMLText));
    std::printf("XMLComment %d\n", (int)sizeof(XMLComment));
    std::printf("XMLDeclaration %d\n", (int)sizeof(XMLDeclaration));
    std::printf("XMLUnknown %d\n", (int)sizeof(XMLUnknown));
    std::printf("XMLAttribute %d\n", (int)sizeof(XMLAttribute));
    std::printf("XMLElement %d\n", (int)sizeof(XMLElement));
    std::printf("XMLDocument %d\n", (int)sizeof(XMLDocument));
    std::printf("XMLPrinter %d\n", (int)sizeof(XMLPrinter));
    std::printf("XMLHandle %d\n", (int)sizeof(XMLHandle));
    std::printf("XMLVisitor %d\n", (int)sizeof(XMLVisitor));
    std::printf("MemPool %d\n", (int)sizeof(MemPool));
    std::printf("MemPoolT40 %d\n", (int)sizeof(MemPoolT<40>));
    std::printf("MemPoolT88 %d\n", (int)sizeof(MemPoolT<88>));
    std::printf("DynArrayI4 %d\n", (int)sizeof(DynArray<int, 4>));
    std::printf("DynArrayP10 %d\n", (int)sizeof(DynArray<XMLNode*, 10>));
    return 0;
}
