// Rung 0 of the density gradient: no templates at all.
//
// The floor. Every rung does the same shape of arithmetic over the same
// number of elements and prints a checksum, so the thing that varies up the
// gradient is how much of the work is TEMPLATE work rather than how much work
// there is. This one is C with classes: fixed arrays, plain loops, free
// functions, and the only header is <cstdio>, which declares no templates.
#include <cstdio>

namespace grad {

struct Vec3 { double x, y, z; };

static Vec3 add(Vec3 a, Vec3 b) { return Vec3{a.x + b.x, a.y + b.y, a.z + b.z}; }
static Vec3 sub(Vec3 a, Vec3 b) { return Vec3{a.x - b.x, a.y - b.y, a.z - b.z}; }
static Vec3 scale(Vec3 a, double s) { return Vec3{a.x * s, a.y * s, a.z * s}; }
static double dot(Vec3 a, Vec3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }

struct Body { Vec3 pos; Vec3 vel; double mass; };

static void step(Body* bodies, int n, double dt) {
  for (int i = 0; i < n; i++) {
    Vec3 acc{0.0, 0.0, 0.0};
    for (int j = 0; j < n; j++) {
      if (i == j) continue;
      Vec3 d = sub(bodies[j].pos, bodies[i].pos);
      double r2 = dot(d, d) + 1e-9;
      acc = add(acc, scale(d, bodies[j].mass / (r2 * r2)));
    }
    bodies[i].vel = add(bodies[i].vel, scale(acc, dt));
  }
  for (int i = 0; i < n; i++)
    bodies[i].pos = add(bodies[i].pos, scale(bodies[i].vel, dt));
}

static double checksum(const Body* bodies, int n) {
  double s = 0.0;
  for (int i = 0; i < n; i++) s += dot(bodies[i].pos, bodies[i].vel) * bodies[i].mass;
  return s;
}

}  // namespace grad

int main() {
  const int n = 64;
  grad::Body bodies[n];
  for (int i = 0; i < n; i++) {
    double f = static_cast<double>(i + 1);
    bodies[i].pos = grad::Vec3{f, f * 0.5, f * 0.25};
    bodies[i].vel = grad::Vec3{0.0, 0.0, 0.0};
    bodies[i].mass = 1.0 + f * 0.01;
  }
  for (int t = 0; t < 8; t++) grad::step(bodies, n, 0.01);
  std::printf("%.6f\n", grad::checksum(bodies, n));
  return 0;
}
