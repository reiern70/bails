package com.clinic.type;

public class KindsPage extends SectionPage {
    public KindsPage() {
        add(new KindPanel("kind"));
        add(flag ? new Label("either", "a") : new Label("either", "b"));
        add(new RepeatingView("more"));
    }
}
