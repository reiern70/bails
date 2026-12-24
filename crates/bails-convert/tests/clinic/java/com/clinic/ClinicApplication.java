package com.clinic;

import com.clinic.pets.PetPage;
import com.clinic.pets.PetsPage;
import org.apache.wicket.protocol.http.WebApplication;

public class ClinicApplication extends WebApplication {
    @Override
    public Class<PetsPage> getHomePage() {
        return PetsPage.class;
    }

    @Override
    protected void init() {
        super.init();
        mountPage("/pets/${id}", PetPage.class);
        mountPage("/visits/#{day}", MainPage.class);
    }
}
