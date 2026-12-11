// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-dev-mcp` — serve the native, repo-anchored MCP developer surface over stdio.
//!
//! Reads the on-disk `generated/dist/gmeow.gts` snapshot from the working tree and
//! passes the repository root to [`gmeow_mcp_dev::dev_server`], which registers the
//! four repo-reading maintenance tools plus the Constitution resource into the
//! consumer surface through the MCP extension seam. Blocks on the JSON-RPC loop until
//! EOF. Exits `0` on a clean EOF, `1` on a failure, with the diagnostic on stderr.

use gmeow_dev_support::dev_common::{fail, project_root, snapshot_bytes};

fn main() {
    std::process::exit(serve());
}

fn serve() -> i32 {
    let root = project_root();
    let bytes = match snapshot_bytes(&root) {
        Ok(b) => b,
        Err(code) => return code,
    };
    let server = match gmeow_mcp_dev::dev_server(&bytes, root) {
        Ok(server) => server,
        Err(e) => return fail(format!("mcp: {e}")),
    };
    match server.run_stdio() {
        Ok(()) => 0,
        Err(e) => fail(format!("mcp: {e}")),
    }
}
