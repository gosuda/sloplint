module Metrics
  class Foreign
    Float = Units::Number
  end

  class Sample
    extend T::Sig

    sig do
      params(
        initial: Float,
        # Calibration and sample times are positional values.
        calibration: Float,
        current: Float,
        unit: String,
        options: T.untyped,
        block: T.untyped
      ).returns(Float)
    end
    def sample(initial, calibration, current, unit: "m", **options, &block)
      (current - initial) * calibration
    end

    sig { params(read: T::Boolean, write: T::Boolean, share: T::Boolean).void }
    def permissions(read, write, share)
      puts read, write, share
    end
  end
end
