final List<Duration> recordedSleeps = [];

void sleep(Duration duration) => recordedSleeps.add(duration);
