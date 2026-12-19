struct record {
	int process;
};

static int get_data(void);

static int counter(void)
{
	static int handle = 0;
	int manage(void);

	handle++;
	return handle + manage() + get_data();
}

int handle(void)
{
	return counter();
}

int manage(void)
{
	return 1;
}

int process(const struct record *r)
{
	return r->process;
}

int parse_data(void)
{
	return get_data();
}

static int get_data(void)
{
	return 1;
}
