// Rung 1: the same arithmetic, through the standard library's containers.
//
// One or two template instantiations each, all of them types a C++ programmer
// writes without thinking about templates at all: vector<double>, a range-for
// over it, std::accumulate. This is the density of most C++ that is not a
// library.
#include <cstdio>
#include <numeric>
#include <vector>

namespace grad {

struct Vec3 { double x, y, z; };

static Vec3 add(Vec3 a, Vec3 b) { return Vec3{a.x + b.x, a.y + b.y, a.z + b.z}; }
static Vec3 sub(Vec3 a, Vec3 b) { return Vec3{a.x - b.x, a.y - b.y, a.z - b.z}; }
static Vec3 scale(Vec3 a, double s) { return Vec3{a.x * s, a.y * s, a.z * s}; }
static double dot(Vec3 a, Vec3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }

struct Body { Vec3 pos; Vec3 vel; double mass; };

static void step(std::vector<Body>& bodies, double dt) {
  const int n = static_cast<int>(bodies.size());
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
  for (Body& b : bodies) b.pos = add(b.pos, scale(b.vel, dt));
}

static double checksum(const std::vector<Body>& bodies) {
  std::vector<double> terms;
  terms.reserve(bodies.size());
  for (const Body& b : bodies) terms.push_back(dot(b.pos, b.vel) * b.mass);
  return std::accumulate(terms.begin(), terms.end(), 0.0);
}

}  // namespace grad

int main() {
  std::vector<grad::Body> bodies;
  bodies.reserve(64);
  for (int i = 0; i < 64; i++) {
    double f = static_cast<double>(i + 1);
    bodies.push_back(grad::Body{grad::Vec3{f, f * 0.5, f * 0.25},
                                grad::Vec3{0.0, 0.0, 0.0}, 1.0 + f * 0.01});
  }
  for (int t = 0; t < 8; t++) grad::step(bodies, 0.01);
  std::printf("%.6f\n", grad::checksum(bodies));
  return 0;
}
