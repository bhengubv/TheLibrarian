// Rung 2: the same arithmetic, buried in the standard library's dearest
// instantiations.
//
// Still no template a programmer wrote: every one of these comes out of
// libstdc++. What rises is how MANY distinct specialisations one unit asks
// for - maps of vectors of pairs, tuples, variant, optional, sort and
// transform at several types, unordered_map with a custom hash. This is the
// density of application code that leans on the library, and it is the rung
// that says whether the gradient is measuring templates or measuring headers.
#include <algorithm>
#include <cstdio>
#include <functional>
#include <map>
#include <numeric>
#include <optional>
#include <string>
#include <tuple>
#include <unordered_map>
#include <variant>
#include <vector>

namespace grad {

struct Vec3 { double x, y, z; };

static Vec3 add(Vec3 a, Vec3 b) { return Vec3{a.x + b.x, a.y + b.y, a.z + b.z}; }
static Vec3 sub(Vec3 a, Vec3 b) { return Vec3{a.x - b.x, a.y - b.y, a.z - b.z}; }
static Vec3 scale(Vec3 a, double s) { return Vec3{a.x * s, a.y * s, a.z * s}; }
static double dot(Vec3 a, Vec3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }

struct Body { Vec3 pos; Vec3 vel; double mass; };

using Tagged = std::tuple<std::string, int, double>;
using Cell = std::variant<int, double, std::string>;
using Groups = std::map<std::string, std::vector<std::pair<int, double>>>;

struct Key { int a; int b; };
struct KeyHash {
  std::size_t operator()(const Key& k) const {
    return std::hash<int>{}(k.a) * 31u + std::hash<int>{}(k.b);
  }
};
struct KeyEq {
  bool operator()(const Key& l, const Key& r) const { return l.a == r.a && l.b == r.b; }
};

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

static std::optional<double> pick(const Cell& c) {
  if (std::holds_alternative<double>(c)) return std::get<double>(c);
  if (std::holds_alternative<int>(c)) return static_cast<double>(std::get<int>(c));
  return std::nullopt;
}

static double checksum(const std::vector<Body>& bodies) {
  Groups groups;
  std::unordered_map<Key, double, KeyHash, KeyEq> grid;
  std::vector<Tagged> tagged;
  std::vector<Cell> cells;

  for (std::size_t i = 0; i < bodies.size(); i++) {
    const Body& b = bodies[i];
    double term = dot(b.pos, b.vel) * b.mass;
    std::string bucket = "b" + std::to_string(i % 7);
    groups[bucket].emplace_back(static_cast<int>(i), term);
    grid[Key{static_cast<int>(i % 8), static_cast<int>(i / 8)}] += term;
    tagged.emplace_back(bucket, static_cast<int>(i), term);
    cells.emplace_back(i % 3 == 0 ? Cell{static_cast<int>(i)}
                                  : (i % 3 == 1 ? Cell{term} : Cell{bucket}));
  }

  std::sort(tagged.begin(), tagged.end(),
            [](const Tagged& l, const Tagged& r) { return std::get<2>(l) < std::get<2>(r); });

  std::vector<double> terms;
  terms.reserve(tagged.size());
  std::transform(tagged.begin(), tagged.end(), std::back_inserter(terms),
                 [](const Tagged& t) { return std::get<2>(t); });

  double s = std::accumulate(terms.begin(), terms.end(), 0.0);
  for (const std::pair<const std::string, std::vector<std::pair<int, double>>>& g : groups)
    for (const std::pair<int, double>& e : g.second) s += e.second * 1e-6;
  for (const std::pair<const Key, double>& e : grid) s += e.second * 1e-6;
  for (const Cell& c : cells) if (std::optional<double> v = pick(c)) s += *v * 1e-9;
  return s;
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
