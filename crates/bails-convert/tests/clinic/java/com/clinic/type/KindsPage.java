package com.clinic.type;

@RolesAllowed("VET")
public class KindsPage extends SectionPage {
    public KindsPage() {
        add(new KindPanel("kind"));
        add(flag ? new Label("either", "a") : new Label("either", "b"));
        if (isOwner()) {
            add(new RepeatingView("more"));
        }
        Label seen = new Label("seen", "yes");
        seen.setEnabled(isOpen());
        add(isOwner() ? seen.setVisibilityAllowed(isDay()) : null);
    }
}
