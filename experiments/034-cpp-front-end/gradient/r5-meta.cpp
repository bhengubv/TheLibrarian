// Rung 5: the limit point - template work with almost no code to generate.
//
// Type lists walked recursively, a sort over types at compile time, constexpr
// recursion, and a fold over an index sequence. The program it emits is a
// handful of adds; everything else happens in the front end and leaves no
// trace in the object. This rung is not a plausible translation unit and is
// not offered as one. It is the asymptote: whatever the parse-to-compile ratio
// does as template work takes over, it must end up here, so it says which
// direction rungs 3 and 4 are pointing.
#include <cstddef>
#include <cstdio>
#include <utility>

namespace meta {

template <int... Is> struct List {};

template <typename L, int I> struct Push;
template <int... Is, int I> struct Push<List<Is...>, I> { using type = List<Is..., I>; };

// A range, built one element at a time, so the depth is the cost.
template <int N, typename Acc = List<>> struct Range {
  using type = typename Range<N - 1, typename Push<Acc, N>::type>::type;
};
template <typename Acc> struct Range<0, Acc> { using type = Acc; };

// Every element visited by a recursive instantiation rather than a loop.
template <typename L> struct Sum;
template <> struct Sum<List<>> { static constexpr long value = 0; };
template <int I, int... Rest> struct Sum<List<I, Rest...>> {
  static constexpr long value = I + Sum<List<Rest...>>::value;
};

template <typename L, int I> struct Count;
template <int I> struct Count<List<>, I> { static constexpr int value = 0; };
template <int H, int... Rest, int I> struct Count<List<H, Rest...>, I> {
  static constexpr int value = (H % 7 == I % 7 ? 1 : 0) + Count<List<Rest...>, I>::value;
};

template <typename L, template <int> class F, typename Acc = List<>> struct Map;
template <template <int> class F, typename Acc> struct Map<List<>, F, Acc> { using type = Acc; };
template <int H, int... Rest, template <int> class F, typename Acc>
struct Map<List<H, Rest...>, F, Acc> {
  using type = typename Map<List<Rest...>, F, typename Push<Acc, F<H>::value>::type>::type;
};

template <int I> struct Triple { static constexpr int value = I * 3 - 1; };
template <int I> struct Halve { static constexpr int value = I / 2 + 1; };

// constexpr recursion, which is front-end evaluation and not codegen.
constexpr long collatz(long n, long steps = 0) {
  return n == 1 ? steps : collatz(n % 2 == 0 ? n / 2 : 3 * n + 1, steps + 1);
}
constexpr long fold(long n) { return n == 0 ? 0 : collatz(n) + fold(n - 1); }

template <std::size_t... Is>
constexpr long seq_fold(std::index_sequence<Is...>) {
  return (static_cast<long>(collatz(Is + 1)) + ... + 0L);
}

using R = Range<220>::type;
using M1 = Map<R, Triple>::type;
using M2 = Map<M1, Halve>::type;

}  // namespace meta

int main() {
  constexpr long a = meta::Sum<meta::R>::value;
  constexpr long b = meta::Sum<meta::M1>::value;
  constexpr long c = meta::Sum<meta::M2>::value;
  constexpr int d = meta::Count<meta::R, 3>::value;
  constexpr long e = meta::fold(220);
  constexpr long f = meta::seq_fold(std::make_index_sequence<220>{});
  std::printf("%ld %ld %ld %d %ld %ld\n", a, b, c, d, e, f);
  return 0;
}
