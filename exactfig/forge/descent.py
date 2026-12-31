"""
An upper bound for the rank of y² = x³ − n²x by complete 2-descent, exact / cota superior del rango por 2-descenso.

E_n : y² = x (x − n)(x + n), n squarefree, has its whole 2-torsion rational, so P ↦ (x, x − n) modulo squares embeds
E(Q)/2E(Q) in pairs (a, b) of classes of Q*/Q*², a and b products of −1, 2 and the primes that divide n (Silverman, *The
Arithmetic of Elliptic Curves*, X.1). The 2-Selmer group is the set of those pairs that, at every place v of S = {∞, 2, the
odd primes p | n}, lie in the image of E(Q_v)/2E(Q_v). It contains E(Q)/2E(Q), of dimension rank + 2 over F_2, so

    rank ≤ dim Sel² − 2.

Each local image is a space over F_2 of known dimension, 1 at ∞, 2 at p, 3 at 2, and it is generated here by points: the
images of the torsion points (0, 0) and (n, 0), (−1, −n) and (n, 2), and at 2 one more point found among x = n·a/b with
small a and b. So the whole computation is linear algebra over F_2 on classes of integers: no search, no floating point,
nothing assumed (no parity, no Birch and Swinnerton-Dyer).

The bound can be larger than the rank (n = 17: the bound is 2, the rank is 0): then it settles nothing, and this module does
not say more.
"""
from __future__ import annotations

MAX_N = 10 ** 12                # factored by trial division: at most 10^6 steps


def prime_factors(n: int) -> list[int]:
    """The primes of a squarefree n ≥ 1, in order; ValueError when a prime divides n twice or n > MAX_N."""
    if n > MAX_N:
        raise ValueError(f"n = {n} is more than {MAX_N}: too large to factor for the 2-descent")
    out, m, d = [], n, 2
    while d * d <= m:
        if m % d == 0:
            out.append(d)
            m //= d
            if m % d == 0:
                raise ValueError(f"the 2-descent needs a squarefree n, and {d}² divides {n}")
        d += 1
    return out + [m] if m > 1 else out


def class_at_2(x: int) -> int:
    """The class of x ≠ 0 in Q_2*/Q_2*² ≅ (Z/2)³ as three bits: the valuation mod 2, then for the odd part u whether
    u ≡ 3 mod 4 and whether u ≡ ±3 mod 8. The class of a product is the XOR of the classes."""
    v = 0
    while x % 2 == 0:
        x //= 2
        v ^= 1
    return v | (x % 4 == 3) << 1 | (x % 8 in (3, 5)) << 2


def class_at_odd(x: int, p: int) -> int:
    """The class of x ≠ 0 in Q_p*/Q_p*² ≅ (Z/2)² as two bits: the valuation mod 2, and whether the unit part is a
    non-residue mod p (Euler's criterion)."""
    v = 0
    while x % p == 0:
        x //= p
        v ^= 1
    return v | (pow(x % p, (p - 1) // 2, p) == p - 1) << 1


def third_point_at_2(n: int) -> tuple[int, int]:
    """(x, x − n) modulo squares of Q_2, for a point of E(Q_2) whose image is not that of a torsion point: x = n·a/b with
    n³·a(a − b)(a + b)/b³ a square of Q_2."""
    torsion = {(class_at_2(u), class_at_2(v)) for u, v in ((1, 1), (-1, -n), (n, 2), (-n, -2 * n))}
    for b in (1, 2, 4, 8):
        for a in range(-32, 33):
            if a in (0, b, -b):
                continue
            x, y, z = (class_at_2(n * t * b) for t in (a, a - b, a + b))
            if x ^ y ^ z == 0 and (x, y) not in torsion:
                return n * a * b, n * (a - b) * b
    raise AssertionError(f"no third generator of E(Q_2)/2E(Q_2) for n = {n}")


def _insert(basis: dict[int, int], v: int) -> bool:
    """Reduce v by the basis (leading bit → vector) and add what is left; whether the span grew."""
    while v:
        top = v.bit_length()
        if top not in basis:
            basis[top] = v
            return True
        v ^= basis[top]
    return False


def selmer_bound(n: int) -> int:
    """dim Sel²(E_n) − 2, an upper bound for the rank of E_n (see the module); n squarefree, 1 ≤ n ≤ MAX_N."""
    odd = [p for p in prime_factors(n) if p > 2]

    def at_every_place(a: int, b: int) -> list[int]:
        """The class of the pair (a, b) at each place, as bits: 2 at ∞, 6 at 2, 4 at each odd prime."""
        return ([(a < 0) | (b < 0) << 1, class_at_2(a) | class_at_2(b) << 3]
                + [class_at_odd(a, p) | class_at_odd(b, p) << 2 for p in odd])

    shifts = [0, 2] + [8 + 4 * i for i in range(len(odd))]
    basis: dict[int, int] = {}
    local = 0
    for pair in ((-1, -n), (n, 2)):                              # the torsion, at each place separately
        local += sum(_insert(basis, c << s) for c, s in zip(at_every_place(*pair), shifts))
    x, y = third_point_at_2(n)
    local += _insert(basis, (class_at_2(x) | class_at_2(y) << 3) << 2)
    if local != 1 + 3 + 2 * len(odd):
        raise AssertionError(f"the local images of E_{n} have dimension {local}")
    units = [-1, 2] + odd
    pairs = [(s, 1) for s in units] + [(1, s) for s in units]
    outside = sum(_insert(basis, sum(c << s for c, s in zip(at_every_place(a, b), shifts))) for a, b in pairs)
    return len(pairs) - outside - 2
