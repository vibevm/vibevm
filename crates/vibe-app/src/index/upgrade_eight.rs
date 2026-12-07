//! Typed promotion of protocol8 records into the current protocol9 shape:
//! no installation or launcher gains a `systemLauncher` flag and no launcher
//! gains per-launcher `env` entries. A home that retains neither still reads
//! and writes `vibe-user-applications/8` or lower
//! (`PROP-059#proxy-index-upgrade`, `PROP-059#launcher-runtime`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::collections::BTreeMap;
use vibe_wire::generated::application::{e7::index as old, e8::index as new};

impl Promote<vibe_wire::generated::shared::ConfigurationRecord>
    for vibe_wire::generated::shared::ConfigurationRecord
{
    fn promote(self) -> Self {
        self
    }
}
impl Promote<vibe_wire::generated::shared::ApplicationPendingTarget>
    for vibe_wire::generated::shared::ApplicationPendingTarget
{
    fn promote(self) -> Self {
        self
    }
}
impl Promote<vibe_wire::generated::shared::ConfigurationParameterOrigin>
    for vibe_wire::generated::shared::ConfigurationParameterOrigin
{
    fn promote(self) -> Self {
        self
    }
}
impl Promote<vibe_wire::generated::shared::SourceEvidence>
    for vibe_wire::generated::shared::SourceEvidence
{
    fn promote(self) -> Self {
        self
    }
}
trait Promote<T> {
    fn promote(self) -> T;
}
impl Promote<String> for String {
    fn promote(self) -> String {
        self
    }
}
impl Promote<bool> for bool {
    fn promote(self) -> bool {
        self
    }
}
impl<T, U> Promote<Option<U>> for Option<T>
where
    T: Promote<U>,
{
    fn promote(self) -> Option<U> {
        self.map(Promote::promote)
    }
}
impl<T, U> Promote<Vec<U>> for Vec<T>
where
    T: Promote<U>,
{
    fn promote(self) -> Vec<U> {
        self.into_iter().map(Promote::promote).collect()
    }
}
impl<T, U> Promote<BTreeMap<String, U>> for BTreeMap<String, T>
where
    T: Promote<U>,
{
    fn promote(self) -> BTreeMap<String, U> {
        self.into_iter().map(|(k, v)| (k, v.promote())).collect()
    }
}
macro_rules! row {($name:ident,[$($field:ident),*] $(, $extra:ident = $default:expr)* )=>{
    impl Promote<new::$name> for old::$name {
        fn promote(self)->new::$name {new::$name {$($field:self.$field.promote(),)* $($extra:$default,)*}}
    }
};}
macro_rules! vocabulary {($name:ident,[$($variant:ident),*])=>{
    impl Promote<new::$name> for old::$name {
        fn promote(self)->new::$name {match self {$(old::$name::$variant=>new::$name::$variant,)*}}
    }
};}
pub(super) fn promote(value: old::ApplicationIndex) -> new::ApplicationIndex {
    value.promote()
}
row!(ApplicationIndex, [protocol, installations, slots]);
row!(AcceptedLicense, [name, accepted_at]);
row!(
    AuthoredCommands,
    [uninstall, force_uninstall, update, interpreter]
);
row!(EnvEntry, [step, op, name, value, previous, previous_kind]);
vocabulary!(EnvOp, [PathPrepend, Set, Unset]);
vocabulary!(ExtrasOutcome, [Done, Failed, Skipped]);
row!(
    ExtrasRecord,
    [
        id,
        applied,
        applied_at,
        applied_outcome,
        observed,
        observed_at,
        observed_outcome
    ]
);
row!(IconSet, [svg, png, ico, icns, symbolic, maskable]);
row!(
    Installation,
    [
        slot,
        package,
        option,
        platform,
        arch,
        method,
        library,
        directory,
        app_root,
        portable,
        launchers,
        public_commands,
        commands,
        features,
        parameters,
        license,
        icon,
        icon_set,
        menu_group,
        categories,
        keywords,
        steps,
        hidden,
        mark,
        requires,
        required_by,
        env,
        held,
        replaced,
        superseded_by,
        configuration,
        pending,
        secret_origins,
        source_evidence,
        path_dirs,
        template,
        migrations,
        migrated,
        extras
    ],
    system_launcher = false
);
row!(
    InstallationTemplate,
    [
        revision,
        produced,
        rendered_sha256,
        digest_source_sha256,
        source_url,
        digest_url
    ]
);
row!(MigrationEntry, [id, name, description, default]);
row!(
    MigrationOutcome,
    [id, from, to, result, step, work, log, at]
);
vocabulary!(MigrationResult, [Done, ExportFailed, ImportFailed, Pending]);
vocabulary!(Interpreter, [PosixSh, WindowsCmd, WindowsPowershell]);
row!(
    Launcher,
    [
        id,
        name,
        description,
        executable,
        args,
        working_directory,
        icon,
        icon_set,
        terminal,
        default,
        kind,
        menu,
        categories,
        keywords,
        generic_name,
        window_class,
        mime_types,
        names,
        descriptions,
        actions,
        source
    ],
    env = BTreeMap::new(),
    system_launcher = false
);
row!(LauncherAction, [id, name, args, icon, icon_set]);
vocabulary!(LauncherKind, [Command, Gui, Tui]);
vocabulary!(LauncherSource, [Authored, DesktopEntry]);
vocabulary!(Mark, [Auto, Manual]);
vocabulary!(Method, [Exe, Msi, Shell, SourceBuild, Steps, TarGz, Zip]);
vocabulary!(Outcome, [Delegated, Done, Failed, Interrupted, Skipped]);
row!(Package, [group, name, version]);
vocabulary!(Phase, [Finish, Prepare]);
row!(PublicCommand, [name, launcher]);
row!(Requirement, [package, key, scope, step, weak]);
vocabulary!(Scope, [Build, Runtime]);
row!(Slot, [default, off, path_env]);
row!(
    StepRecord,
    [
        id,
        kind,
        phase,
        outcome,
        uninstall,
        force_uninstall,
        interpreter
    ]
);
vocabulary!(ValueKind, [ExpandString, String]);
