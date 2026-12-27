//! Generates the `OpenTranscribe` engine's messages and services from its copied contract, without a `protoc` binary:
//! `protox` reads the proto (<https://docs.rs/protox/0.10.0>) and `tonic-prost-build` writes the code
//! (<https://docs.rs/tonic-prost-build/0.14.11>). The same steps as the engine's own build.

const ROOT: &str = "proto";
const FILE: &str = "proto/ot_engine/v1/engine.proto";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed={FILE}");
    let descriptors = protox::compile([FILE], [ROOT])?;
    tonic_prost_build::configure()
        .build_transport(false)
        .emit_rerun_if_changed(false)
        // The server side is only the tests' fake engine, which answers a part of the contract.
        .generate_default_stubs(true)
        // The one large message of an event otherwise sets the size of all of them.
        .boxed(".ot_engine.v1.JobEvent.kind.result")
        .boxed(".ot_engine.v1.JobEvent.kind.analysis_part")
        .compile_fds(descriptors)?;
    Ok(())
}
