import type { DevicesState } from "./backend/devices.ts";
import { SvelteMap } from "svelte/reactivity";

import type { Backend } from "./backend/types.ts";
import { t } from "./i18n/index.svelte.ts";
import type { Locator } from "./reader/locator.ts";

/** What the interface knows about the other devices of the person. */
export class DevicesView {
  readonly #backend: Backend;
  readonly #fail: (reason: unknown) => void;
  #state = $state.raw<DevicesState | null>(null);
  /** The last place on another device that the person did not want, for each book. */
  readonly declined = new SvelteMap<string, Locator>();

  /**
   * @param backend - Where the exchange with the devices runs.
   * @param fail - Gets the errors of the commands.
   */
  constructor(backend: Backend, fail: (reason: unknown) => void) {
    this.#backend = backend;
    this.#fail = fail;
  }

  /** The devices and what they do, or `null` before the answer. */
  get state(): DevicesState | null {
    return this.#state;
  }

  /** Whether the person has another device. */
  get hasOthers(): boolean {
    return (this.#state?.devices.length ?? 0) > 0;
  }

  /**
   * Gives the name of a device. The person can have removed it a moment ago.
   *
   * @param id - The device.
   */
  nameOf(id: string): string {
    const device = this.#state?.devices.find((other) => other.id === id);
    return device?.name ?? t("devices.unknown");
  }

  /** Follows the changes until the caller stops it. */
  follow(): () => void {
    let isFollowing = true;
    const show = (state: DevicesState): void => {
      if (isFollowing) this.#state = state;
    };
    const changes = this.#backend.onDevicesChanged(show);
    // The first state comes after the subscription, so no change is lost between them.
    changes
      .then(() => this.#backend.devices())
      .then(show)
      .catch(this.#fail);
    return () => {
      isFollowing = false;
      changes
        .then((stop) => {
          stop();
        })
        .catch(this.#fail);
    };
  }
}
