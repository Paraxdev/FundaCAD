//! Driving a mechanism, FundaCAD 1's mechanismTool.ts: the joint tool's arrow along a slider drive's axis, or its dial
//! about a revolute one.

use fundacad_core::body_ids::same_but_map;
use glam::DVec3;
use gpui::Context;

use super::axis_handles::Part;
use super::gizmo_joint::{self, Frame, Handles};
use super::Viewport;
use crate::i18n::{self, tr};
use crate::tools::{self, joint, mechanism};

pub(super) struct Drive {
    pub(super) feature: String,
    pub(super) field: &'static str,
    /// Kept from the last build that had one, as a value the linkage cannot reach builds none.
    axis: (DVec3, DVec3),
    /// Where the linkage stood at the start, when the step held no value of its own.
    unset: Option<f64>,
    /// The parameter that holds the value, written with it.
    pub(super) param: Option<String>,
}

impl Viewport {
    fn drive(&self) -> Option<&Drive> {
        self.drive.as_ref().filter(|d| self.tool.as_ref().is_some_and(|t| t.feature == d.feature))
    }

    /// The handle of the mechanism the tool drives, None for any other tool.
    pub(super) fn drive_frame(&self) -> Option<Frame> {
        let d = self.drive()?;
        let value = mechanism::drive_of(tools::feature(self.doc()?, &d.feature)?)?.1?;
        let axis = self.joint_axis(&d.feature).unwrap_or(d.axis);
        let slides = d.field == "offset";
        let frame = gizmo_joint::frame_of(axis, if slides { [value, 0.0] } else { [0.0, value] });
        Some(Frame { only: Some(if slides { Part::Arrow } else { Part::Arc }), ..frame })
    }

    pub(super) fn drive_write(&mut self, value: f64, cx: &mut Context<Self>) -> Option<Result<(), String>> {
        let (field, param) = self.drive().map(|d| (d.field, d.param.clone()))?;
        self.run_edit(|r, d| mechanism::set_drive(d, &r.feature, field, value, param.as_deref()), cx)
    }

    /// The handle of the mechanism `id`. False, saying so, where only its value rows can change it: no drive, one an
    /// expression holds, or a build without its axis.
    pub fn open_mechanism_step(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(f) = self.doc().and_then(|d| tools::feature(d, id)).filter(|f| mechanism::is(f)).cloned() else {
            return false;
        };
        let opened = match self.drive_start(id, &f) {
            Some(drive) => self.drive_open(drive, cx),
            None => Err(i18n::t("edit.valuesInHistory")),
        };
        let ok = opened.is_ok();
        if let Err(why) = opened {
            self.say(why, cx);
        }
        ok
    }

    fn drive_start(&self, id: &str, f: &serde_json::Value) -> Option<Drive> {
        let (field, value) = mechanism::drive_of(f)?;
        let param = super::blend::bound_param(self.doc()?, id, field).ok()?;
        let axis = joint::axis(&self.datums.mesh.as_ref()?.result, id)?;
        let unset = match value {
            Some(_) => None,
            None => Some(mechanism::stands_at(&self.datums.mesh.as_ref()?.result, id)?),
        };
        Some(Drive { feature: id.into(), field, axis, unset, param })
    }

    fn drive_open(&mut self, drive: Drive, cx: &mut Context<Self>) -> Result<(), String> {
        let id = drive.feature.clone();
        let name = self.doc().map(|d| crate::timeline::labels::name_of(d, &id)).unwrap_or_default();
        let label = tr!("step.label.editStep", step = name);
        let (field, unset, of) = (drive.field, drive.unset, id.clone());
        let seed = move |d: &mut tools::Doc| match unset {
            Some(value) => mechanism::set_drive(d, &of, field, value, None),
            None => Ok(()),
        };
        self.begin_tool(i18n::t("tool.mechanism"), label, id, Vec::new(), seed, cx)?;
        self.mark_ambient(true);
        self.joint = Handles::default();
        self.drive = Some(drive);
        self.stops_look(cx);
        Ok(())
    }

    /// The document before the drive opened, while it only differs by the value the drive opened with, which a step
    /// left alone must not keep.
    pub(super) fn drive_unedited(&self) -> Option<&tools::Doc> {
        let d = self.drive()?;
        let before = &self.tool.as_ref()?.before;
        let mut opened = before.clone();
        mechanism::set_drive(&mut opened, &d.feature, d.field, d.unset?, None).ok()?;
        same_but_map(&opened, self.doc()?).then_some(before)
    }
}
