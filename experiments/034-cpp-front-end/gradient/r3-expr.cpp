// Rung 3: expression templates, at the depth a user of such a library writes.
//
// Each expression below is three or four operators deep, which is what
// `vel = vel + acc * dt` looks like in any linear-algebra library. One
// instantiation per distinct expression SHAPE, at one element type and one
// size.
#include <cstdio>

#include "expr.hpp"

namespace grad {

using V = Vec<double, 64>;

static double run() {
  V pos, vel, acc, mass;
  for (std::size_t i = 0; i < 64; i++) {
    double f = static_cast<double>(i + 1);
    pos.at(i) = f;
    vel.at(i) = 0.0;
    acc.at(i) = f * 0.5;
    mass.at(i) = 1.0 + f * 0.01;
  }
  double s = 0.0;
  for (int t = 0; t < 8; t++) {
    vel = vel + acc * 0.01;
    pos = pos + vel * 0.01;
    V d = pos - vel;
    V w = d * mass;
    s += sum(w + d * 0.5);
    s += sum(pos * mass - vel);
    s += sum((pos + vel) * (mass - acc));
  }
  return s;
}

}  // namespace grad

int main() {
  std::printf("%.6f\n", grad::run());
  return 0;
}
