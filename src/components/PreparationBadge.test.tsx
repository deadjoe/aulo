// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import PreparationBadge from "./PreparationBadge";
import * as models from "../lib/models";
vi.mock("../lib/models", async (original) => ({
  ...(await original<typeof import("../lib/models")>()),
  desktopModelsAvailable: vi.fn(() => true),
  getModelStatus: vi.fn(),
}));
const status = (
  phase: models.ModelPhase,
  verified = false,
): models.ModelStatus => ({
  phase,
  operation: null,
  completedBytes: 0,
  totalBytes: 100,
  currentFile: null,
  message: "",
  modelRoot: null,
  modelsVerified: verified,
  runtimeState: "not_bundled",
  generationReady: false,
});
beforeEach(() => vi.clearAllMocks());
afterEach(cleanup);

describe("PreparationBadge", () => {
  it("asks for the music models while they are missing", async () => {
    vi.mocked(models.getModelStatus).mockResolvedValue(status("not_started"));
    render(<PreparationBadge onOpen={() => undefined} />);
    expect(
      await screen.findByRole("button", { name: /Set up the music models/ }),
    ).toBeInTheDocument();
  });

  it("stays away on a computer that cannot make songs", async () => {
    // No engine plan (an old graphics card or driver, too little memory): the models
    // have no status, and checking them would not help.
    vi.mocked(models.getModelStatus).mockRejectedValue(
      "This graphics card is too old for Aulo.",
    );
    const { container } = render(<PreparationBadge onOpen={() => undefined} />);
    await waitFor(() => expect(models.getModelStatus).toHaveBeenCalled());
    await Promise.resolve();
    expect(container).toBeEmptyDOMElement();
    expect(screen.queryByText(/Check the music models/)).toBeNull();
  });

  it("is gone once the models are ready", async () => {
    vi.mocked(models.getModelStatus).mockResolvedValue(
      status("verified", true),
    );
    const { container } = render(<PreparationBadge onOpen={() => undefined} />);
    await waitFor(() => expect(models.getModelStatus).toHaveBeenCalled());
    expect(container).toBeEmptyDOMElement();
  });
});
