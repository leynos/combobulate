//! RI-1: a prepared plan names the engine and the kernels it will use.
//!
//! These are the route module's own contracts: an input-only plan names no
//! kernel, repeated additions name one distinct kernel, and the rendering is the
//! one a report and a diagnostic read. The test that binds the reported symbol
//! to the Verus provenance record stays beside `dispatch_add`, because that is
//! where the constant it checks is declared.

use super::{ExecutorId, KernelId};
use crate::{
    array::Array,
    expr::{AExpr, add, identity},
    plan::NativeExecutor,
};

/// An expression over `width` ones, whose sums stay small.
fn expr_of(width: usize) -> AExpr { Array::from_i64(vec![1; width]).expr() }

/// The executor every case uses.
fn engine() -> NativeExecutor { NativeExecutor::sequential() }

/// RI-1: a prepared plan reports the engine it was prepared for.
#[test]
fn route_names_the_sequential_engine() {
    let plan = expr_of(3)
        .prepare(&engine())
        .expect("an input has no shape to disagree about");
    assert_eq!(
        plan.route().executor(),
        ExecutorId::NativeSequential,
        "a plan's route must name the engine that will run it"
    );
    assert_eq!(
        plan.route().executor(),
        engine().id(),
        "the route's engine must be the id the engine itself reports"
    );
}

/// RI-1: an input-only plan dispatches to no kernel.
#[test]
fn input_only_plan_reports_no_kernel() {
    let plan = expr_of(4)
        .then(&identity())
        .prepare(&engine())
        .expect("an identity has no shape to disagree about");
    assert!(
        plan.route().kernels().is_empty(),
        "an input-only plan runs no kernel body, so its route must name none"
    );
}

/// RI-1: two addition steps report one distinct kernel, in first-use order.
#[test]
fn repeated_additions_report_one_distinct_kernel() {
    let shared = add().apply(&expr_of(2), &expr_of(2));
    let plan = add()
        .apply(&shared, &shared)
        .prepare(&engine())
        .expect("equal shapes agree");
    assert_eq!(
        plan.route().kernels(),
        &[KernelId::add()][..],
        "a plan with two additions dispatches to one distinct kernel body"
    );
}

/// RI-1: the route's rendering names the executor and each kernel.
#[test]
fn a_route_renders_its_executor_and_kernels() {
    let plan = add()
        .apply(&expr_of(2), &expr_of(2))
        .prepare(&engine())
        .expect("equal shapes agree");
    assert_eq!(
        plan.route().to_string(),
        "native.sequential [combobulate_kernel::elementwise_add::add_i64_into]",
        "a route must render as its executor followed by its kernel symbols"
    );
    let input_only = expr_of(2)
        .prepare(&engine())
        .expect("an input has no shape to disagree about");
    assert_eq!(
        input_only.route().to_string(),
        "native.sequential",
        "a route with no kernel must not render an empty bracket pair"
    );
}

/// RI-1: a kernel identity renders as the symbol the proof record binds.
#[test]
fn a_kernel_renders_its_symbol() {
    assert_eq!(
        KernelId::add().to_string(),
        KernelId::add().symbol(),
        "a kernel's rendering must be the symbol a route report names"
    );
}
