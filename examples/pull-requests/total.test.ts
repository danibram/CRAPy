import assert from "node:assert/strict";
import { TAX_RATE, total } from "./modules/total";

assert.equal(TAX_RATE, 0.2);
assert.equal(total(100), 120);
assert.equal(total(103), 124);
