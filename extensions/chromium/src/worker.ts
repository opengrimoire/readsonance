import { serveButton } from "./add.ts";
import "./browser.ts";
import { serve } from "./session.ts";

serve(chrome);
serveButton(chrome);
