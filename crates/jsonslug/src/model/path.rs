//! Resolve index/FTS fields without interpolating paths into SQL.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use serde_json::Value;
pub(crate) fn resolve<'a>(item: &'a Value, field: &str) -> Option<&'a Value> {
    if field.starts_with('/') {
        item.pointer(field)
    } else {
        field
            .trim_start_matches('.')
            .split('.')
            .try_fold(item, |v, k| v.get(k))
    }
}
