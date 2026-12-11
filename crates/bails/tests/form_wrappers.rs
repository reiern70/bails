//! A component that wraps another one and is a form part of its own, with another state, forwards every answer the
//! form asks of the wrapped one (#384): [`InState`], the component of a data page's tree.

use bails::{InState, Loaded};
use bails_test::Probe;

#[test]
fn a_component_in_the_state_of_a_data_page_forwards_every_answer_of_what_it_wraps() {
    for probe in Probe::ALL {
        probe.assert_forwarded_by(&InState(probe), &Loaded::new((), ()));
    }
}
