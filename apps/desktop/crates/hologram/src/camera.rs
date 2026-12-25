use std::time::Duration;

/// How far the camera rests from the hull, in how far the hull reaches from its centre.
const DISTANCE: f32 = 2.7;
/// How near and far the camera can zoom, in the distance at rest.
const NEAREST: f32 = 0.507;
const FARTHEST: f32 = 1.96;
const YAW: f32 = 0.628;
const PITCH: f32 = 0.5;
const STEEPEST: f32 = 1.5;
/// How fast the camera moves to where it should be, per second.
const SPEED: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub position: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
}

/// A camera around the hull that glides to where it should be. Independent of the size of the hull: distances are in
/// how far the hull reaches.
#[derive(Clone, Debug)]
pub struct Camera {
    /// Yaw, pitch, and the logarithm of the distance.
    target: [f32; 3],
    current: [f32; 3],
}

impl Default for Camera {
    fn default() -> Self {
        let rest = [YAW, PITCH, DISTANCE.ln()];
        Self { target: rest, current: rest }
    }
}

impl Camera {
    pub fn rotate(&mut self, yaw: f32, pitch: f32) {
        self.target[0] += yaw;
        self.target[1] = (self.target[1] + pitch).clamp(-STEEPEST, STEEPEST);
    }

    /// Farther for a `factor` above 1.
    pub fn zoom(&mut self, factor: f32) {
        let rest = DISTANCE.ln();
        self.target[2] = (self.target[2] + factor.ln()).clamp(rest + NEAREST.ln(), rest + FARTHEST.ln());
    }

    /// Moves on; false when it is where it should be.
    pub fn advance(&mut self, elapsed: Duration) -> bool {
        let left = (-SPEED * elapsed.as_secs_f32()).exp();
        for (current, target) in self.current.iter_mut().zip(self.target) {
            *current = target + (*current - target) * left;
        }
        self.current.iter().zip(self.target).any(|(current, target)| (current - target).abs() > 0.0002)
    }

    pub fn eye(&self) -> Eye {
        let [yaw, pitch, distance] = self.current;
        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        let (sin_pitch, cos_pitch) = pitch.sin_cos();
        let back = [sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch];
        Eye {
            position: back.map(|value| value * distance.exp()),
            right: [cos_yaw, 0.0, -sin_yaw],
            up: [-sin_yaw * sin_pitch, cos_pitch, -cos_yaw * sin_pitch],
            forward: back.map(|value| -value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glides_to_where_it_is_turned_and_stops() {
        let mut camera = Camera::default();
        assert!(!camera.advance(Duration::from_millis(16)));
        let before = camera.eye();
        camera.rotate(1.0, 10.0);
        assert_eq!(camera.eye(), before);
        assert!(camera.advance(Duration::from_millis(16)));
        assert!(!camera.advance(Duration::from_secs(5)));
        assert!((camera.current[1] - STEEPEST).abs() < 0.001);
    }

    #[test]
    fn stays_outside_the_hull() {
        let mut camera = Camera::default();
        camera.zoom(0.0001);
        camera.advance(Duration::from_secs(5));
        let distance = camera.eye().position.iter().map(|value| value * value).sum::<f32>().sqrt();
        assert!((distance - DISTANCE * NEAREST).abs() < 0.001);
    }
}
