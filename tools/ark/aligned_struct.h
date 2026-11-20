// A stand-in for ecmascript/base/aligned_struct.h.
//
// The original declares `template<size_t, typename> struct OffsetAt;` as a
// member of AlignedStruct and then writes `template<> struct OffsetAt<0,
// TypeList<>>` - an explicit specialisation in class scope, which GCC
// refuses and Clang accepts. Everything here is compile-time offset
// arithmetic, so the fix is to lift the three cases to namespace scope,
// where the same shapes are legal partial specialisations, and have the
// member alias point at them. The numbers are unchanged.
#ifndef ECMASCRIPT_BASE_ALIGNED_STRUCT_H
#define ECMASCRIPT_BASE_ALIGNED_STRUCT_H

#include <cstddef>
#include <cstdint>
#include <type_traits>

#include "ecmascript/base/bit_helper.h"

namespace panda::ecmascript::base {
template<typename...>
struct TypeList {};

template<typename T>
struct TypeList<T> {
    using Head = T;
    using Next = TypeList<>;
    static constexpr size_t Size = 1;
};

template<typename T, typename... Res>
struct TypeList<T, Res...> {
    using Head = T;
    using Next = TypeList<Res...>;
    static constexpr size_t Size = 1 + sizeof...(Res);
};

// The element alignment travels as a parameter because these now live
// outside the class that used to supply it.
template<size_t index, typename List, size_t EAS>
struct AlignedOffsetAt;

template<size_t EAS>
struct AlignedOffsetAt<0, TypeList<>, EAS> {
    static constexpr size_t OFFSET64 = 0;
    static constexpr size_t OFFSET32 = 0;
};

template<typename Head, typename... Res, size_t EAS>
struct AlignedOffsetAt<0, TypeList<Head, Res...>, EAS> {
    static constexpr size_t OFFSET64 = 0;
    static constexpr size_t OFFSET32 = 0;
};

template<size_t index, typename Head, typename... Res, size_t EAS>
struct AlignedOffsetAt<index, TypeList<Head, Res...>, EAS> {
    static_assert(std::is_class<Head>::value);
    static constexpr size_t OFFSET64 =
        RoundUp(Head::SizeArch64, EAS) + AlignedOffsetAt<index - 1, TypeList<Res...>, EAS>::OFFSET64;
    static constexpr size_t OFFSET32 =
        RoundUp(Head::SizeArch32, EAS) + AlignedOffsetAt<index - 1, TypeList<Res...>, EAS>::OFFSET32;
};

template<size_t ElementAlign, typename... Ts>
struct AlignedStruct {
    static constexpr size_t EAS = ElementAlign;

    using ElemTypeList = TypeList<Ts...>;
    static constexpr size_t NumOfTypes = ElemTypeList::Size;

    template<size_t index, typename List>
    using OffsetAt = AlignedOffsetAt<index, List, ElementAlign>;

    template<size_t index>
    static size_t GetOffset(bool isArch32)
    {
        return isArch32 ? AlignedOffsetAt<index, ElemTypeList, ElementAlign>::OFFSET32
                        : AlignedOffsetAt<index, ElemTypeList, ElementAlign>::OFFSET64;
    }

    static constexpr size_t SizeArch32 = AlignedOffsetAt<NumOfTypes, ElemTypeList, ElementAlign>::OFFSET32;
    static constexpr size_t SizeArch64 = AlignedOffsetAt<NumOfTypes, ElemTypeList, ElementAlign>::OFFSET64;
};

struct AlignedPointer {
    static constexpr size_t SizeArch32 = sizeof(uint32_t);
    static constexpr size_t SizeArch64 = sizeof(uint64_t);
    static constexpr size_t Size()
    {
        return sizeof(uintptr_t);
    }
};

struct AlignedSize {
    static constexpr size_t SizeArch32 = sizeof(uint32_t);
    static constexpr size_t SizeArch64 = sizeof(uint64_t);
    static constexpr size_t Size()
    {
        return sizeof(uintptr_t);
    }
};

struct AlignedUint64 {
    static constexpr size_t SizeArch32 = sizeof(uint64_t);
    static constexpr size_t SizeArch64 = sizeof(uint64_t);
    static constexpr size_t Size()
    {
        return sizeof(uint64_t);
    }
};

struct AlignedUint32 {
    static constexpr size_t SizeArch32 = sizeof(uint32_t);
    static constexpr size_t SizeArch64 = sizeof(uint32_t);
    static constexpr size_t Size()
    {
        return sizeof(uint32_t);
    }
};

struct AlignedUint8 {
    static constexpr size_t SizeArch32 = sizeof(uint8_t);
    static constexpr size_t SizeArch64 = sizeof(uint8_t);
    static constexpr size_t Size()
    {
        return sizeof(uint8_t);
    }
};

struct AlignedBool {
    static constexpr size_t SizeArch32 = sizeof(bool);
    static constexpr size_t SizeArch64 = sizeof(bool);
    static constexpr size_t Size()
    {
        return sizeof(bool);
    }
};
}  // namespace panda::ecmascript::base
#endif  // ECMASCRIPT_BASE_ALIGNED_STRUCT_H
