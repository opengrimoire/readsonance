import type { AnalysisStatus, Backend, Subject } from "./backend/types.ts";

/** What the interface knows about one of the analyses. */
export class AnalysisView {
  readonly #backend: Backend;
  readonly #subject: Subject;
  readonly #fail: (reason: unknown) => void;
  #status = $state.raw<AnalysisStatus>({ state: "idle" });

  /**
   * @param backend - Where the analysis runs.
   * @param subject - What the analysis is about.
   * @param fail - Gets the errors of the commands.
   */
  constructor(backend: Backend, subject: Subject, fail: (reason: unknown) => void) {
    this.#backend = backend;
    this.#subject = subject;
    this.#fail = fail;
  }

  /** What the analysis does now. */
  get status(): AnalysisStatus {
    return this.#status;
  }

  /** Follows the changes until the caller stops it. */
  follow(): () => void {
    let isFollowing = true;
    const show = (status: AnalysisStatus): void => {
      if (isFollowing) this.#status = status;
    };
    const changes = this.#backend.onAnalysisChanged(this.#subject, show);
    // The first status comes after the subscription, so no change is lost between them.
    changes
      .then(() => this.#backend.analysisStatus(this.#subject))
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

  /** Continues the analysis, and downloads the model when it is missing. */
  readonly resume = (): void => {
    this.#backend.resumeAnalysis(this.#subject).catch(this.#fail);
  };

  /** Stops the analysis or the download. */
  readonly stop = (): void => {
    this.#backend.stopAnalysis(this.#subject).catch(this.#fail);
  };
}
