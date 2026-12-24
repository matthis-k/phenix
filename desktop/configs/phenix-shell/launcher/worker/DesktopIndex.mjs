import * as Postings from "../logic/SearchPostings.mjs";

// Nodes have parent cycles and stay on the GUI thread. Their positions in
// the incoming depth-first stream are stable for this generation only.
let job = null;

function sendPage() {
    const { revision, tables, index } = job;
    const rows = [];
    let size = 0;
    while (tables.length && size < 512) {
        const name = tables[0];
        if (!job.keys) job.keys = Object.keys(index[name]);
        const key = job.keys.pop();
        if (key === undefined) {
            tables.shift();
            job.keys = null;
            continue;
        }
        const values = index[name][key];
        rows.push([name, key, values]);
        size += 1 + values.length;
    }
    const done = !tables.length;
    if (done) job = null;
    WorkerScript.sendMessage({ revision, rows, done });
}

WorkerScript.onMessage = function(message) {
    const { revision, fields, first, last } = message;
    try {
        if (first) job = { revision, index: Postings.empty(), count: 0 };
        if (!job || job.revision !== revision) return;
        if (fields) {
            for (const node of fields) {
                for (const field of node) Postings.addField(job.index, field, job.count);
                ++job.count;
            }
            if (!last) {
                WorkerScript.sendMessage({ revision, more: true });
                return;
            }
            job.tables = Object.keys(job.index);
        }
        sendPage();
    } catch (error) {
        job = null;
        WorkerScript.sendMessage({ revision, error: String(error) });
    }
};
