//! Settings → Music players → Riff: runs the client (crate::riff).

use super::{Ctx, Feature};
use std::sync::Arc;

pub struct Riff;

impl Feature for Riff {
    fn name(&self) -> &'static str {
        "riff"
    }

    fn start(&self, ctx: &Arc<Ctx>) {
        tokio::spawn(crate::riff::run(ctx.engine.clone(), ctx.outbox.clone(), crate::riff::BASE.into()));
    }
}
