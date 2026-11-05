// Rung 4: the same library, used the way a dear C++ build uses one.
//
// Two things rise together here and both are front-end work. Expressions nest
// up to a dozen operators, so each one instantiates a dozen distinct class
// templates and a dozen `operator[]` bodies; and the whole set is instantiated
// at SIX (type, size) pairs, which multiplies every one of those by six.
// Nothing in it is runtime work the optimiser cannot fold - after inlining it
// is the same loops rung 3 has.
//
// If the ratio of a parse to a compile is flat from rung 0 to here, then
// template-heavy C++ is dear in a way a parse pays for too, and Plan 6's item
// B fires.
#include <cstdio>

#include "expr.hpp"

namespace grad {

template <typename T, std::size_t N>
static double run_one() {
  Vec<T, N> a, b, c, d, e;
  for (std::size_t i = 0; i < N; i++) {
    double f = static_cast<double>(i + 1);
    a.at(i) = T(f);
    b.at(i) = T(f * 0.5);
    c.at(i) = T(1.0 + f * 0.01);
    d.at(i) = T(f * 0.25);
    e.at(i) = T(2.0);
  }
  double s = 0.0;
  for (int t = 0; t < 4; t++) {
    s += sum(a + b * c - d / e);
    s += sum((a + b) * (c - d) + (e * 0.5 - a) * (b + c));
    s += sum(a * b + c * d - e * a + b * c - d * e + a * 0.25);
    s += sum(((a + b) * (c + d) - (e + a) * (b + c)) + ((d - e) * (a - b)));
    s += sum((a - b * c) + (d / e * a) - (b + c * d) + (e - a * b) * 0.125);
    s += sum((((a + b) + c) + d) + e + (((a * b) * c) * d) * e);
    s += sum((a + b * c - d / e) * (c + d * e - a / b) + (e + a * b));
    s += sum((a * 0.5 + b * 0.25) - (c * 0.125 + d * 0.0625) + e * 2.0);
    Vec<T, N> acc = a + b * c;
    acc = acc + (d - e) * 0.5;
    acc = acc * c + a;
    s += sum(acc - b + acc * 0.5);
  }
  return s;
}

}  // namespace grad

int main() {
  double s = 0.0;
  s += grad::run_one<double, 16>();
  s += grad::run_one<double, 64>();
  s += grad::run_one<double, 256>();
  s += grad::run_one<float, 16>();
  s += grad::run_one<float, 64>();
  s += grad::run_one<float, 256>();
  std::printf("%.6f\n", s);
  return 0;
}
