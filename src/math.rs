//! Small vector helpers and rigid transforms.

pub type V = [f64; 3];

pub fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V, s: f64) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: V) -> V {
    let l = len(a);
    if l > 1e-30 { mul(a, 1.0 / l) } else { [0.0; 3] }
}
pub fn axis(i: usize, s: f64) -> V {
    let mut v = [0.0; 3];
    v[i] = s;
    v
}

/// Rotation (or mirror) `m`, stored as rows, then a move by `t`.
#[derive(Clone, Copy, Debug)]
pub struct Xf {
    pub m: [V; 3],
    pub t: V,
}

impl Xf {
    pub const ID: Xf = Xf { m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0; 3] };

    pub fn shift(t: V) -> Xf {
        Xf { t, ..Xf::ID }
    }
    /// Right-handed turn about one axis.
    pub fn turn(ax: usize, degrees: f64) -> Xf {
        // Quarter turns are kept exact so flat faces stay exactly flat.
        let q = degrees.rem_euclid(360.0);
        let (s, c) = match q {
            0.0 => (0.0, 1.0),
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            _ => q.to_radians().sin_cos(),
        };
        let (b, d) = ((ax + 1) % 3, (ax + 2) % 3);
        let mut m = Xf::ID.m;
        m[b][b] = c;
        m[b][d] = -s;
        m[d][b] = s;
        m[d][d] = c;
        Xf { m, t: [0.0; 3] }
    }
    pub fn flip(ax: usize) -> Xf {
        let mut x = Xf::ID;
        x.m[ax][ax] = -1.0;
        x
    }
    pub fn rot(&self, p: V) -> V {
        [dot(self.m[0], p), dot(self.m[1], p), dot(self.m[2], p)]
    }
    /// Inverse of `rot`.
    pub fn unrot(&self, p: V) -> V {
        let m = &self.m;
        [
            m[0][0] * p[0] + m[1][0] * p[1] + m[2][0] * p[2],
            m[0][1] * p[0] + m[1][1] * p[1] + m[2][1] * p[2],
            m[0][2] * p[0] + m[1][2] * p[1] + m[2][2] * p[2],
        ]
    }
    /// `self` applied after `o`.
    pub fn after(&self, o: &Xf) -> Xf {
        let mut m = [[0.0; 3]; 3];
        for r in 0..3 {
            for c in 0..3 {
                m[r][c] = (0..3).map(|k| self.m[r][k] * o.m[k][c]).sum();
            }
        }
        Xf { m, t: add(self.rot(o.t), self.t) }
    }
}
