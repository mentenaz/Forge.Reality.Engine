// SPDX-License-Identifier: GPL-3.0-or-later
//! What an object's surface is like. Color comes from its mesh's faces; the
//! material says how those faces take the light and how much shows through.

/// The surface of one object. The default is what objects looked like before
/// there were materials: solid, with a faint sheen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// How solid it is, from 0 (not seen but for its highlights) to 1.
    pub opacity: f32,
    /// How bright the reflection of the lamp is, from 0 to 1.
    pub shine: f32,
    /// How small that reflection is, from 1 (spread wide) to 256 (a point).
    pub sharpness: f32,
    /// From 0 to 1: a metal takes less of the lamp's light on its own, mirrors
    /// the sky and ground, and colors its reflections.
    pub metallic: f32,
    /// From 0 to 1: how much it shows a brightened form of its own color,
    /// whatever the light.
    pub glow: f32,
}

impl Material {
    /// Solid, with a faint sheen.
    pub const DEFAULT: Self = Self {
        opacity: 1.0,
        shine: 0.16,
        sharpness: 24.0,
        metallic: 0.0,
        glow: 0.0,
    };
    /// Solid, with no reflection at all.
    pub const MATTE: Self = Self {
        shine: 0.0,
        ..Self::DEFAULT
    };
    /// Polished metal.
    pub const METAL: Self = Self {
        shine: 0.7,
        sharpness: 12.0,
        metallic: 1.0,
        ..Self::DEFAULT
    };
    /// Mostly clear, with a small bright reflection.
    pub const GLASS: Self = Self {
        opacity: 0.35,
        shine: 0.6,
        sharpness: 80.0,
        ..Self::DEFAULT
    };
    /// Bright, as if lit from inside. It does not light other objects.
    pub const GLOWING: Self = Self {
        glow: 0.85,
        ..Self::DEFAULT
    };

    /// Whether every value is within its range.
    pub fn is_valid(&self) -> bool {
        let share = 0.0..=1.0;
        [self.opacity, self.shine, self.metallic, self.glow]
            .iter()
            .all(|value| share.contains(value))
            && (1.0..=256.0).contains(&self.sharpness)
    }

    /// Whether anything shows through it.
    pub fn is_transparent(&self) -> bool {
        self.opacity < 1.0
    }
}

impl Default for Material {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::Material;

    #[test]
    fn the_ready_made_materials_are_valid() {
        for material in [
            Material::DEFAULT,
            Material::MATTE,
            Material::METAL,
            Material::GLASS,
            Material::GLOWING,
        ] {
            assert!(material.is_valid(), "{material:?}");
        }
        assert!(Material::GLASS.is_transparent());
        assert!(!Material::default().is_transparent());
    }

    #[test]
    fn values_outside_their_ranges_are_not_valid() {
        let spoilt: [fn(&mut Material); 6] = [
            |material| material.opacity = 1.5,
            |material| material.shine = -0.1,
            |material| material.sharpness = 0.0,
            |material| material.sharpness = 300.0,
            |material| material.metallic = f32::NAN,
            |material| material.glow = f32::INFINITY,
        ];
        for (case, spoil) in spoilt.into_iter().enumerate() {
            let mut material = Material::DEFAULT;
            spoil(&mut material);
            assert!(!material.is_valid(), "case {case}");
        }
    }
}
