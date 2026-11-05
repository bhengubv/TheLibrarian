// The expression-template header the top of the gradient is built on.
//
// This is the construct Plan 6's item B names: a template whose whole purpose
// is to move work into the front end. Every `a + b * c` builds a NEW TYPE
// rather than a temporary, so an expression nested k deep instantiates k
// distinct class templates and k operator[] bodies, and the optimiser then
// collapses the whole tree into one loop. That is the shape the plan is asking
// about - a compile that is dear for front-end reasons, which a parse pays in
// full and codegen does not.
//
// It is hand-written because no expression-template library is on this machine
// and installing one would be an environment change nobody asked for. The
// construct is the standard one: CRTP base, operators returning nodes that
// hold references, evaluation through a subscript.
#ifndef GRAD_EXPR_HPP
#define GRAD_EXPR_HPP

#include <cstddef>

namespace grad {

template <typename Derived>
struct Expr {
  const Derived& self() const { return static_cast<const Derived&>(*this); }
  double operator[](std::size_t i) const { return self()[i]; }
  std::size_t size() const { return self().size(); }
};

template <typename T, std::size_t N>
struct Vec : Expr<Vec<T, N>> {
  T v[N];
  Vec() { for (std::size_t i = 0; i < N; i++) v[i] = T(0); }
  template <typename E>
  Vec(const Expr<E>& e) { for (std::size_t i = 0; i < N; i++) v[i] = T(e.self()[i]); }
  template <typename E>
  Vec& operator=(const Expr<E>& e) {
    for (std::size_t i = 0; i < N; i++) v[i] = T(e.self()[i]);
    return *this;
  }
  double operator[](std::size_t i) const { return static_cast<double>(v[i]); }
  T& at(std::size_t i) { return v[i]; }
  std::size_t size() const { return N; }
};

#define GRAD_BINARY(Name, op)                                                  \
  template <typename L, typename R>                                            \
  struct Name : Expr<Name<L, R>> {                                             \
    const L& l; const R& r;                                                    \
    Name(const L& a, const R& b) : l(a), r(b) {}                               \
    double operator[](std::size_t i) const { return l[i] op r[i]; }            \
    std::size_t size() const { return l.size(); }                              \
  };                                                                           \
  template <typename L, typename R>                                            \
  Name<L, R> operator op(const Expr<L>& a, const Expr<R>& b) {                 \
    return Name<L, R>(a.self(), b.self());                                     \
  }

GRAD_BINARY(AddE, +)
GRAD_BINARY(SubE, -)
GRAD_BINARY(MulE, *)
GRAD_BINARY(DivE, /)
#undef GRAD_BINARY

template <typename E>
struct ScaleE : Expr<ScaleE<E>> {
  const E& e; double s;
  ScaleE(const E& a, double b) : e(a), s(b) {}
  double operator[](std::size_t i) const { return e[i] * s; }
  std::size_t size() const { return e.size(); }
};

template <typename E>
ScaleE<E> operator*(const Expr<E>& e, double s) { return ScaleE<E>(e.self(), s); }

template <typename E>
double sum(const Expr<E>& e) {
  double s = 0.0;
  for (std::size_t i = 0; i < e.size(); i++) s += e.self()[i];
  return s;
}

}  // namespace grad

#endif
