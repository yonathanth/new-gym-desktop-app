// Sound utility for playing attendance feedback sounds

// Preload audio files for better performance
const successAudio = new Audio("/sounds/success.mp3");
const failureAudio = new Audio("/sounds/failure.mp3");

// Set default volume
successAudio.volume = 0.7;
failureAudio.volume = 0.7;

// Preload the audio files
successAudio.preload = "auto";
failureAudio.preload = "auto";

// Volume control function
export function setSoundVolume(volume: number) {
  const clampedVolume = Math.max(0, Math.min(1, volume));
  successAudio.volume = clampedVolume;
  failureAudio.volume = clampedVolume;
}

export function playSuccessSound() {
  try {
    // Reset to beginning and play
    successAudio.currentTime = 0;
    successAudio.play().catch(console.error);
  } catch (error) {
    console.error("Failed to play success sound:", error);
  }
}

export function playFailureSound() {
  try {
    // Reset to beginning and play
    failureAudio.currentTime = 0;
    failureAudio.play().catch(console.error);
  } catch (error) {
    console.error("Failed to play failure sound:", error);
  }
}

export function playAttendanceSound(result: {
  was_recorded_now: boolean;
  checked_in_today: boolean;
  status: string;
  message: string;
}) {
  const message = result.message.toLowerCase();

  // Success: New attendance was recorded AND member is active
  if (result.was_recorded_now && result.status === "active") {
    playSuccessSound();
    return;
  }

  // Success (neutral): Already checked in today AND member is active
  if (result.checked_in_today && result.status === "active") {
    playSuccessSound();
    return;
  }

  // Failure: Any error conditions or non-active members
  if (
    result.status === "late" || // Staff scanned after expected check-in time
    result.status === "pending" || // Member is pending
    result.status === "inactive" || // Member is inactive
    result.status === "frozen" || // Member is still frozen
    result.status === "unknown" || // API error
    result.status === "nomatch" || // No fingerprint match
    message.includes("failed") || // Explicit failure message
    message.includes("error") || // Error in message
    message.includes("pending") || // Pending status message
    message.includes("inactive") || // Inactive status message
    message.includes("frozen") // Frozen status message
  ) {
    playFailureSound();
    return;
  }

  // Default: play failure sound for any other case (safer approach)
  playFailureSound();
}
