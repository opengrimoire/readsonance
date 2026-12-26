/** This module runs before the parsers, because the first import runs first. */
import { watchAddresses } from "./files.ts";

watchAddresses();
