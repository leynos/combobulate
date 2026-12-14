"""Compose the executable identity tuple a kernel proof record is about.

DL-14 of the 1.2.2 ExecPlan fixes what "the same operation" means across the
catalogue, the facade and the verified body: a catalogue id, the operation the
facade dispatches, a dtype, the kernel symbol, a digest of the executable file,
a digest of the specification file, and the semantic policy the two must agree
on.

Each kernel proof states its own identity as a :class:`KernelIdentity`, and
:func:`identity` composes the tuple the record publishes. The tuple lives here
rather than in the driver so the driver stays a pipeline and this file stays a
statement of identity. It reads no file and runs no solver: the caller
supplies the two digests it has already computed, and this module only says
what they are digests *of*.

For example, ``make verus-kernel`` writes the tuple into each kernel's
``provenance.json`` beside the observations it identifies.
"""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class KernelIdentity:
    """The operation, symbol and semantic policy one kernel proof is about.

    The executable and specification paths are repository-relative so the
    record can name a file a reader can find, and so the digests the caller
    supplies can be checked against the same paths.
    """

    catalogue_id: str
    operation: str
    dtype: str
    symbol: str
    policy: str
    executable: str
    specification: str


# The catalogue entry that specifies elementwise addition.
ADD_IDENTITY = KernelIdentity(
    catalogue_id="V001",
    operation="add",
    dtype="I64",
    symbol="combobulate_kernel::elementwise_add::add_i64_into",
    policy="checked-i64",
    executable="crates/combobulate-kernel/src/elementwise_add.rs",
    specification="crates/combobulate-kernel/verus/elementwise_add_contract.rs",
)

# V034 `size` is the catalogue entry for logical element counts. The kernel
# multiplies `usize` extents, so the dtype is the target's pointer-sized
# unsigned integer rather than the I64 the facade publishes.
CARDINALITY_IDENTITY = KernelIdentity(
    catalogue_id="V034",
    operation="size",
    dtype="USIZE",
    symbol="combobulate_kernel::cardinality::checked_cardinality",
    policy="checked-cardinality",
    executable="crates/combobulate-kernel/src/cardinality.rs",
    specification="crates/combobulate-kernel/verus/cardinality_contract.rs",
)


def identity(
    kernel: KernelIdentity,
    executable_digest: str,
    specification_digest: str,
) -> dict:
    """Return the identity tuple binding one record to one operation.

    The two digests are structural, so they survive re-formatting but change
    when the code does, which is what makes the record a statement about the
    body a reader can still find::

        >>> tuple_ = identity(ADD_IDENTITY, 'ast-sha256:aa', 'ast-sha256:bb')
        >>> tuple_['operation']['catalogue_id'] == tuple_['catalogue_id']
        True
    """
    return {
        "catalogue_id": kernel.catalogue_id,
        "operation": {
            "name": kernel.operation,
            "catalogue_id": kernel.catalogue_id,
        },
        "dtype": kernel.dtype,
        "symbol": kernel.symbol,
        "executable": {
            "path": kernel.executable,
            "digest": executable_digest,
        },
        "specification": {
            "path": kernel.specification,
            "digest": specification_digest,
        },
        "semantic_policy": kernel.policy,
    }