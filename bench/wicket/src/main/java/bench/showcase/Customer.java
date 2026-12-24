package bench.showcase;

import java.io.Serializable;

/**
 * A customer, as the table shows it and the form edits it.
 */
public class Customer implements Serializable
{
	private static final long serialVersionUID = 1L;

	private int id;
	private String name;
	private String email;
	private String city;
	private Integer credit;

	public Customer(int id, String name, String email, String city, int credit)
	{
		this.id = id;
		this.name = name;
		this.email = email;
		this.city = city;
		this.credit = credit;
	}

	Customer(Customer other)
	{
		this(other.id, other.name, other.email, other.city, other.credit);
	}

	public int getId()
	{
		return id;
	}

	public String getName()
	{
		return name;
	}

	public void setName(String name)
	{
		this.name = name;
	}

	public String getEmail()
	{
		return email;
	}

	public void setEmail(String email)
	{
		this.email = email;
	}

	public String getCity()
	{
		return city;
	}

	public void setCity(String city)
	{
		this.city = city;
	}

	public Integer getCredit()
	{
		return credit;
	}

	public void setCredit(Integer credit)
	{
		this.credit = credit;
	}
}
