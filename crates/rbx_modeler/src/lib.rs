//! Polygon modeling as a list of steps. A [`Recipe`] says "a box, push its
//! top, round its edges"; [`build`] replays it from nothing into one closed
//! mesh. The editor's 3D Modeling tab, the MCP tool and a saved model all
//! hold the same list, so any step can be changed later and undoing one is
//! taking it out.
//!
//! There's no window and no GPU in here.

mod corners;
mod edit;
mod forms;
mod mesh;
mod ops;
mod recipe;
pub mod rig;
mod save;
mod select;
mod shade;
mod shapes;
mod step;
mod words;

pub use corners::Corners;
pub use mesh::{Face, Mesh};
pub use recipe::Recipe;
pub use rig::{Bone, Piece};
pub use select::Select;
pub use shapes::turned;
pub use step::{Axis, Look, Radius, Step};

/// Roblox refuses a union with more triangles than this.
pub const MAX_TRIANGLES: usize = 20_000;
/// Where a recipe is given up on: far past what can be used, and before a
/// slip (`repeat` of a `repeat`) eats the machine.
pub const MAX_FACES: usize = 200_000;
/// Steps in one recipe.
pub const MAX_STEPS: usize = 500;

/// A step that could not be done, by its place in the list (from 1, as the
/// tab shows them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub step: usize,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "step {}: {}", self.step, self.message)
    }
}

/// What a recipe makes.
#[derive(Debug, Clone, Default)]
pub struct Built {
    pub mesh: Mesh,
    /// Things that went another way than asked (a bevel narrowed to fit).
    pub notes: Vec<String>,
}

/// Replays `recipe` from nothing. The error names the first step that
/// failed; [`build_until`] gives what stood before it.
pub fn build(recipe: &Recipe) -> Result<Built, Problem> {
    build_until(recipe, recipe.steps.len())
}

/// The model after its first `count` steps.
pub fn build_until(recipe: &Recipe, count: usize) -> Result<Built, Problem> {
    if recipe.steps.len() > MAX_STEPS {
        return Err(Problem {
            step: MAX_STEPS + 1,
            message: format!("a model takes at most {MAX_STEPS} steps"),
        });
    }
    let mut built = Built::default();
    for (at, step) in recipe.steps.iter().take(count).enumerate() {
        let problem = |message: String| Problem {
            step: at + 1,
            message,
        };
        let note = ops::apply(&mut built.mesh, step).map_err(problem)?;
        if step.look().is_some() {
            let made = built.mesh.faces.iter_mut().filter(|f| f.last);
            made.for_each(|f| f.step = at as u32);
        }
        built
            .notes
            .extend(note.map(|n| format!("step {}: {n}", at + 1)));
        if built.mesh.faces.len() > MAX_FACES {
            return Err(problem(format!(
                "this makes {} faces, more than {MAX_FACES}",
                built.mesh.faces.len()
            )));
        }
        if built.mesh.points.iter().any(|p| !p.is_finite()) {
            return Err(problem("a number here is too large or not a number".into()));
        }
    }
    if count > 0 && !built.mesh.closed() {
        built.notes.push(
            "the model isn't closed, so Roblox would show a box instead: change the last step"
                .into(),
        );
    }
    built.notes.extend(rig::loose(&built.mesh));
    Ok(built)
}
